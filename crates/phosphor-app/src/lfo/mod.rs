//! LFOs on a track's controls, as the song keeps them.
//!
//! A track carries up to eight, each on one of its own controls: a knob on
//! its instrument's panel, a knob on one of its effects, its fader, pan or
//! a send. The arithmetic of the swing is [`phosphor_core::modulation`]'s;
//! what is here is everything that knows about tracks — which controls can
//! carry one, what their travel is, where the player's own setting is kept,
//! what a control is called, and what the engine is told.
//!
//! **The setting is the player's.** An LFO never writes into the panel's
//! values, an effect's, the fader or the pan: those are its base, and they
//! are what is saved, put in a preset and undone. The engine is handed the
//! base with the LFO and swings around it; the screen draws the base and a
//! marker where the swing has the control now.

pub mod panel;
pub mod session;

use phosphor_core::fx::{FxTarget, SendSlot};
use phosphor_core::mixer::MixerCommand;
pub use phosphor_core::modulation::{ChainEdit, Division, Lfo, LfoSpec, Shape, Taper, Target, MAX_LFOS};

use crate::midi_learn::Mix;
use crate::state::{FxType, InstrumentType, TrackState};

/// A track's LFOs: eight places, each holding one or none. A place keeps
/// its number for as long as its LFO lives, and the engine's places are
/// numbered the same, so one number names an LFO on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lfos([Option<Lfo>; MAX_LFOS]);

impl Lfos {
    #[must_use]
    pub fn get(&self, slot: usize) -> Option<&Lfo> {
        self.0.get(slot)?.as_ref()
    }

    pub fn get_mut(&mut self, slot: usize) -> Option<&mut Lfo> {
        self.0.get_mut(slot)?.as_mut()
    }

    /// The place of the LFO on `target`, if it has one. A control carries
    /// one at most.
    #[must_use]
    pub fn slot_of(&self, target: Target) -> Option<usize> {
        self.iter().find(|(_, lfo)| lfo.target == target).map(|(slot, _)| slot)
    }

    /// The first free place; `None` when all eight are taken.
    #[must_use]
    pub fn free_slot(&self) -> Option<usize> {
        self.0.iter().position(Option::is_none)
    }

    /// Put `lfo` in the first free place; `None` when all eight are taken.
    pub fn add(&mut self, lfo: Lfo) -> Option<usize> {
        let slot = self.free_slot()?;
        self.0[slot] = Some(lfo);
        Some(slot)
    }

    pub fn remove(&mut self, slot: usize) -> Option<Lfo> {
        self.0.get_mut(slot)?.take()
    }

    /// Every LFO, with its place, in place order.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &Lfo)> {
        self.0.iter().enumerate().filter_map(|(slot, lfo)| Some((slot, lfo.as_ref()?)))
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.iter().count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.0.iter().all(Option::is_some)
    }

    /// The track's inserts changed order: each LFO on one follows its
    /// effect, and one whose effect went goes with it — the rule the engine
    /// applies to the same edit (see [`Target::after`]).
    pub fn follow(&mut self, edit: ChainEdit) {
        for place in &mut self.0 {
            *place = place.and_then(|mut lfo| {
                lfo.target = lfo.target.after(edit)?;
                Some(lfo)
            });
        }
    }
}

/// Why a control cannot carry an LFO, in the player's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A selector, a switch, a stepped control: it has no travel between
    /// its positions to swing along.
    Switch,
    /// A bus or the master: LFOs are a track's.
    NotATrack,
    /// All eight places on the track are taken.
    Full,
}

impl Refusal {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Switch => "a switch can't wobble \u{00b7} pick a knob",
            Self::NotATrack => "LFOs live on tracks for now",
            Self::Full => "all 8 LFOs in use \u{00b7} remove one in [trk fx]",
        }
    }
}

/// Whether `track` can carry LFOs: an instrument, an audio track or a
/// group — not a bus or the master.
#[must_use]
pub fn takes_lfos(track: &TrackState) -> bool {
    !track.is_bus()
}

/// The travel of `target` on `track`, when it is a control an LFO can move:
/// a knob, in the shape its own readout follows.
///
/// # Errors
///
/// [`Refusal::Switch`] for anything with positions rather than travel, and
/// for a control that is not there (an effect taken out, a panel shorter
/// than the number).
pub fn taper(track: &TrackState, target: Target) -> Result<Taper, Refusal> {
    let unit = Taper::Linear { min: 0.0, max: 1.0 };
    match target {
        Target::Instrument(param) => {
            let instrument = track.instrument_type.ok_or(Refusal::Switch)?;
            if param >= track.synth_params.len() {
                return Err(Refusal::Switch);
            }
            let stepped = match instrument.plugin() {
                Some(id) => crate::plugins::layout(id).and_then(|l| l.params.get(param).map(|p| p.steps > 1)).unwrap_or(false),
                None => crate::discrete::is_discrete(instrument, param),
            };
            if stepped { Err(Refusal::Switch) } else { Ok(unit) }
        }
        Target::Effect { slot, param } => {
            let fx = track.fx_chain.get(slot).ok_or(Refusal::Switch)?;
            match fx.fx_type {
                FxType::Plugin(id) => {
                    let layout = crate::plugins::layout(id).ok_or(Refusal::Switch)?;
                    let p = layout.params.get(param).ok_or(Refusal::Switch)?;
                    if p.steps > 1 {
                        return Err(Refusal::Switch);
                    }
                    Ok(Taper::Linear { min: p.min as f32, max: p.max as f32 })
                }
                builtin => effect_taper(&crate::fx::param_info(builtin, param).ok_or(Refusal::Switch)?),
            }
        }
        Target::Volume => Ok(Taper::Decibels {
            floor_db: TrackState::VOLUME_FLOOR_DB,
            top_db: 20.0 * phosphor_core::project::TrackConfig::MAX_VOLUME.log10(),
        }),
        Target::Pan => Ok(Taper::Linear { min: -1.0, max: 1.0 }),
        Target::Send(_) => Ok(Taper::Decibels { floor_db: TrackState::SEND_FLOOR_DB, top_db: TrackState::MAX_SEND_DB }),
    }
}

/// A built-in effect's control as a knob, from its declared unit: counted
/// controls and switches (no unit, or a slope) have none, frequencies and
/// times travel by ratio, everything else evenly. The EQ's Q and the
/// reverb's size are the two knobs with no unit to say so.
fn effect_taper(info: &phosphor_core::fx::FxParamInfo) -> Result<Taper, Refusal> {
    let counted = matches!(info.unit, "" | "dB/oct") && !matches!(info.name, "q" | "size");
    if counted {
        return Err(Refusal::Switch);
    }
    let by_ratio = matches!(info.unit, "Hz" | "ms" | "s") || info.name == "q";
    Ok(if by_ratio && info.min > 0.0 {
        Taper::Log { min: info.min, max: info.max }
    } else {
        Taper::Linear { min: info.min, max: info.max }
    })
}

/// Where the player has `target` set: the value an LFO on it swings round.
#[must_use]
pub fn base(track: &TrackState, target: Target) -> Option<f32> {
    match target {
        Target::Instrument(param) => track.synth_params.get(param).copied(),
        Target::Effect { slot, param } => track.fx_chain.get(slot)?.params.get(param).copied(),
        Target::Volume => Some(track.volume),
        Target::Pan => Some(track.pan),
        Target::Send(send) => Some(track.send(send)),
    }
}

/// The settings of every LFO-carried control on an instrument or an
/// effect, to be put back after a rebuild reads a plugin's controls over
/// them (see [`put_bases`]).
#[must_use]
pub fn bases(track: &TrackState) -> Vec<(Target, f32)> {
    track
        .lfos
        .iter()
        .filter(|(_, lfo)| !lfo.target.is_strip())
        .filter_map(|(_, lfo)| Some((lfo.target, base(track, lfo.target)?)))
        .collect()
}

/// Put back what [`bases`] kept. A plugin rebuilt from a state saved in
/// the middle of a swing reads back wherever the swing had it; the setting
/// is the player's, and the engine is told it with the LFO (see
/// [`commands`]).
pub fn put_bases(track: &mut TrackState, kept: &[(Target, f32)]) {
    for &(target, value) in kept {
        let place = match target {
            Target::Instrument(param) => track.synth_params.get_mut(param),
            Target::Effect { slot, param } => track.fx_chain.get_mut(slot).and_then(|fx| fx.params.get_mut(param)),
            Target::Volume | Target::Pan | Target::Send(_) => None,
        };
        if let Some(place) = place {
            *place = value;
        }
    }
}

/// What the engine is told for `lfo` on `track`: the LFO, the control's
/// setting and its travel. `None` while the control is not one an LFO can
/// move — an instrument swapped for another, an effect not built — when
/// the LFO is kept but does nothing.
#[must_use]
pub fn spec(track: &TrackState, lfo: &Lfo) -> Option<LfoSpec> {
    Some(LfoSpec { lfo: *lfo, base: base(track, lfo.target)?, taper: taper(track, lfo.target).ok()? })
}

/// Whether `lfo` is doing anything: its control is there and can carry it,
/// and, on a plugin, the plugin is playing. One that is not is drawn red.
#[must_use]
pub fn is_live(track: &TrackState, lfo: &Lfo) -> bool {
    let plugin_silent = match lfo.target {
        Target::Instrument(_) => track.instrument_type.and_then(InstrumentType::plugin).is_some()
            && crate::plugins::slot_is_silent(track.plugin.as_ref()),
        Target::Effect { slot, .. } => track.fx_chain.get(slot).is_some_and(|fx| {
            fx.fx_type.plugin().is_some() && crate::plugins::slot_is_silent(fx.plugin.as_ref())
        }),
        Target::Volume | Target::Pan | Target::Send(_) => false,
    };
    !plugin_silent && spec(track, lfo).is_some()
}

/// The engine's commands for LFO place `slot` on `track`: an instrument's or
/// an effect's control set to its setting first — a plugin rebuilt from a
/// state saved mid-swing holds wherever the swing was, and a plugin that
/// takes modulation swings around the value it holds — then the LFO, or
/// nothing in its place.
pub fn place_commands(track: &TrackState, slot: usize, out: &mut Vec<MixerCommand>) {
    let Some(track_id) = track.mixer_id else { return };
    let spec = track.lfos.get(slot).and_then(|lfo| spec(track, lfo));
    if let Some(spec) = spec {
        match spec.lfo.target {
            Target::Instrument(param_index) => {
                out.push(MixerCommand::SetParameter { track_id, param_index, value: spec.base });
            }
            Target::Effect { slot, param } => {
                out.push(MixerCommand::SetFxParam { target: FxTarget::Track(track_id), slot, param, value: spec.base });
            }
            Target::Volume | Target::Pan | Target::Send(_) => {}
        }
    }
    out.push(MixerCommand::SetLfo { track_id, slot, spec });
}

/// Every LFO the track carries, for a build: what a fresh engine track
/// needs, which holds none.
pub fn commands(track: &TrackState, out: &mut Vec<MixerCommand>) {
    for (slot, _) in track.lfos.iter() {
        place_commands(track, slot, out);
    }
}

/// The LFOs on a track's instrument controls, once its slot has been given
/// `playing`: told again when that is the track's own instrument — its
/// panel was just replayed into it — and stopped while the slot is lent to
/// another, as a sampler's source mode lends it.
pub fn after_instrument(track: &TrackState, playing: InstrumentType, out: &mut Vec<MixerCommand>) {
    let Some(track_id) = track.mixer_id else { return };
    let own = track.instrument_type == Some(playing);
    for (slot, _) in track.lfos.iter().filter(|(_, lfo)| matches!(lfo.target, Target::Instrument(_))) {
        if own {
            place_commands(track, slot, out);
        } else {
            out.push(MixerCommand::SetLfo { track_id, slot, spec: None });
        }
    }
}

/// All eight places, held or not, for an engine track that may hold LFOs
/// the mirror no longer has: after an undo, or an instrument swapped.
pub fn resync(track: &TrackState, out: &mut Vec<MixerCommand>) {
    for slot in 0..MAX_LFOS {
        place_commands(track, slot, out);
    }
}

/// The control an LFO on a strip control turns.
#[must_use]
pub fn strip_target(mix: Mix) -> Target {
    match mix {
        Mix::Volume => Target::Volume,
        Mix::Pan => Target::Pan,
        Mix::SendA => Target::Send(SendSlot::A),
        Mix::SendB => Target::Send(SendSlot::B),
    }
}

/// What the player calls `target` on `track`: `cutoff`, `rvb mix`,
/// `eq3 freq`, `pan`.
#[must_use]
pub fn name(track: &TrackState, target: Target) -> String {
    match target {
        Target::Instrument(param) => track
            .instrument_type
            .and_then(|i| crate::preset::param_names(i).get(param).map(str::to_string))
            .unwrap_or_else(|| format!("control {}", param + 1)),
        Target::Effect { slot, param } => {
            let Some(fx) = track.fx_chain.get(slot) else { return format!("fx {} control {}", slot + 1, param + 1) };
            let control = match fx.fx_type {
                FxType::Plugin(id) => crate::plugins::layout(id)
                    .and_then(|l| l.params.get(param).map(|p| p.name.clone()))
                    .unwrap_or_else(|| format!("control {}", param + 1)),
                FxType::Eq => match phosphor_dsp::fx::eq::param_address(param) {
                    Some((band, _)) => format!("{}{}", band + 1, phosphor_dsp::fx::eq::param_name(param)),
                    None => "trim".into(),
                },
                builtin => crate::fx::param_info(builtin, param).map_or_else(|| format!("control {}", param + 1), |p| p.name.to_string()),
            };
            format!("{} {control}", fx.fx_type.short())
        }
        Target::Volume => "volume".into(),
        Target::Pan => "pan".into(),
        Target::Send(SendSlot::A) => "send a".into(),
        Target::Send(SendSlot::B) => "send b".into(),
    }
}

/// A seed for a new LFO's sample and hold. Any number will do — it is
/// saved, so what matters is that the song keeps it, not where it came
/// from — and two LFOs made a moment apart step differently.
#[must_use]
pub fn fresh_seed() -> u32 {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    (nanos as u32) ^ ((nanos >> 32) as u32).rotate_left(7)
}

#[cfg(test)]
mod tests;
