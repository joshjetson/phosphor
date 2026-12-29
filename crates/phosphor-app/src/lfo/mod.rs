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

use phosphor_core::fx::FxTarget;
use phosphor_core::mixer::MixerCommand;
pub use phosphor_core::modulation::{ChainEdit, Division, Lfo, LfoSpec, Shape, Taper, Target, MAX_LFOS};

use crate::midi_learn::Mix;
use crate::state::{FxType, InstrumentType, TrackState};

/// A track's LFOs: eight places, each holding one or none. A place keeps
/// its number for as long as its LFO lives, and the engine's places are
/// numbered the same, so one number names an LFO on both sides.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lfos([Option<Place>; MAX_LFOS]);

/// One LFO and what it was made on: the instrument, for an LFO on an
/// instrument's control — another instrument's control of the same number
/// is another control, and the LFO waits, drawn red, until its own comes
/// back — and a plugin's own id for the control, for an LFO on a plugin's
/// — a plugin update can reorder its panel, and the id finds the control
/// wherever it went.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub lfo: Lfo,
    pub made_on: Option<InstrumentType>,
    pub param_id: Option<u32>,
}

impl Place {
    /// `lfo`, made on `track` as it is now.
    #[must_use]
    pub fn on(track: &TrackState, lfo: Lfo) -> Self {
        Self { lfo, made_on: made_on(track, lfo.target), param_id: plugin_param_id(track, lfo.target) }
    }
}

/// The instrument a control of `target` on `track` belongs to: the
/// track's, for an instrument's control; nothing for any other.
#[must_use]
pub fn made_on(track: &TrackState, target: Target) -> Option<InstrumentType> {
    target.is_instrument().then_some(track.instrument_type).flatten()
}

impl Lfos {
    #[must_use]
    pub fn get(&self, slot: usize) -> Option<&Lfo> {
        Some(&self.0.get(slot)?.as_ref()?.lfo)
    }

    pub fn get_mut(&mut self, slot: usize) -> Option<&mut Lfo> {
        Some(&mut self.0.get_mut(slot)?.as_mut()?.lfo)
    }

    /// The LFO in place `slot` with what it was made on.
    #[must_use]
    pub fn place(&self, slot: usize) -> Option<&Place> {
        self.0.get(slot)?.as_ref()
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

    /// Put `place` in the first free place; `None` when all eight are taken.
    pub fn add_place(&mut self, place: Place) -> Option<usize> {
        let slot = self.free_slot()?;
        self.0[slot] = Some(place);
        Some(slot)
    }

    /// Put `lfo` in the first free place, made on nothing in particular.
    pub fn add(&mut self, lfo: Lfo) -> Option<usize> {
        self.add_place(Place { lfo, made_on: None, param_id: None })
    }

    pub fn remove(&mut self, slot: usize) -> Option<Lfo> {
        Some(self.0.get_mut(slot)?.take()?.lfo)
    }

    /// Every LFO, with its place, in place order.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &Lfo)> {
        self.0.iter().enumerate().filter_map(|(slot, place)| Some((slot, &place.as_ref()?.lfo)))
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
            *place = place.and_then(|mut place| {
                place.lfo.target = place.lfo.target.after(edit)?;
                Some(place)
            });
        }
    }
}

/// A plugin's own id for the control `target` names, when it is a plugin's
/// and the plugin's panel is known.
#[must_use]
pub fn plugin_param_id(track: &TrackState, target: Target) -> Option<u32> {
    let (plugin, param) = plugin_of(track, target)?;
    Some(crate::plugins::layout(plugin)?.params.get(param)?.id)
}

/// The plugin `target` is on, and the control's place on its panel.
fn plugin_of(track: &TrackState, target: Target) -> Option<(crate::plugins::PluginId, usize)> {
    match target {
        Target::Instrument(param) => Some((track.instrument_type?.plugin()?, param)),
        Target::Effect { slot, param } => Some((track.fx_chain.get(slot)?.fx_type.plugin()?, param)),
        Target::Volume | Target::Pan | Target::Send(_) => None,
    }
}

/// Where the LFO in place `slot` is now: its own control, found by the
/// plugin's id for it when there is one and the plugin's panel is known.
/// `None` while that control is nowhere — the instrument it was made on
/// swapped for another, a plugin update that dropped the control — and the
/// LFO waits, drawn red.
#[must_use]
pub fn resolved(track: &TrackState, slot: usize) -> Option<Target> {
    let place = track.lfos.place(slot)?;
    resolve(track, place.lfo.target, place.made_on, place.param_id)
}

/// Where a control saved as `target` — made on `made_on`, a plugin's
/// control known by `param_id` — is on `track` now; `None` while it is
/// nowhere. The one rule an LFO's place and an automation lane's both
/// follow (see [`crate::envelope`]).
#[must_use]
pub fn resolve(track: &TrackState, target: Target, made_on: Option<InstrumentType>, param_id: Option<u32>) -> Option<Target> {
    if made_on.is_some_and(|made_on| track.instrument_type != Some(made_on)) {
        return None;
    }
    let Some(id) = param_id else { return Some(target) };
    let Some((plugin, _)) = plugin_of(track, target) else { return Some(target) };
    // A plugin whose panel is not known yet — not built this run, or not
    // installed — keeps the place it was saved at.
    let Some(layout) = crate::plugins::layout(plugin) else { return Some(target) };
    let index = layout.index_of(id)?;
    Some(match target {
        Target::Instrument(_) => Target::Instrument(index),
        Target::Effect { slot, .. } => Target::Effect { slot, param: index },
        strip => strip,
    })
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
    /// The channel EQ's knobs: a learned knob or the Deck turns them, an
    /// LFO does not yet.
    Eq,
    /// A send on a hardware synth's track, whose sound never comes in.
    Hardware,
}

impl Refusal {
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Switch => "a switch can't wobble \u{00b7} pick a knob",
            Self::NotATrack => "LFOs live on tracks for now",
            Self::Full => "all 8 LFOs in use \u{00b7} remove one in [trk fx]",
            Self::Eq => "no LFO on the EQ yet \u{00b7} M teaches it a knob",
            Self::Hardware => crate::midi_out::NO_SENDS,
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
        Target::Send(_) if track.external_out().is_some() => Err(Refusal::Hardware),
        Target::Send(_) => Ok(Taper::Decibels { floor_db: TrackState::SEND_FLOOR_DB, top_db: TrackState::MAX_SEND_DB }),
    }
}

/// A built-in effect's control as a knob, read from its declared unit:
/// counted controls and switches (no unit, or a slope) have none,
/// frequencies and times travel by ratio, everything else evenly. The EQ's
/// Q, the reverb's size and the vintage sampler's filter and brilliance —
/// the machine's own 0–99 and ±50 scales — are the knobs with no unit to
/// say so.
///
/// A reading of the effects' own tables rather than a flag in them: every
/// table already says what unit a control is in, and that is what decides.
/// The guess is pinned control by control by a test
/// (`every_built_in_effect_control_is_read_as_its_panel_shows_it`), so a
/// control added to an effect fails it until someone has said which kind
/// it is.
fn effect_taper(info: &phosphor_core::fx::FxParamInfo) -> Result<Taper, Refusal> {
    let counted = matches!(info.unit, "" | "dB/oct") && !matches!(info.name, "q" | "size" | "filter" | "brill");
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
/// effect, by LFO place, to be put back after a rebuild reads a plugin's
/// controls over them (see [`put_bases`]).
#[must_use]
pub fn bases(track: &TrackState) -> Vec<(usize, f32)> {
    track
        .lfos
        .iter()
        .filter(|(_, lfo)| !lfo.target.is_strip())
        .filter_map(|(slot, lfo)| Some((slot, base(track, lfo.target)?)))
        .collect()
}

/// Put back what [`bases`] kept, on each LFO's control wherever the
/// plugin's panel now has it — and keep that place. A plugin rebuilt from a
/// state saved in the middle of a swing reads back wherever the swing had
/// it; the setting is the player's, and the engine is told it with the LFO
/// (see [`commands`]). An LFO whose control cannot be found keeps its place
/// and writes nothing.
pub fn put_bases(track: &mut TrackState, kept: &[(usize, f32)]) {
    for &(slot, value) in kept {
        let Some(target) = resolved(track, slot) else { continue };
        if let Some(lfo) = track.lfos.get_mut(slot) {
            lfo.target = target;
        }
        if let Some(setting) = setting_mut(track, target) {
            *setting = value;
        }
    }
}

/// The mirror's own copy of an instrument's or an effect's control.
pub(crate) fn setting_mut(track: &mut TrackState, target: Target) -> Option<&mut f32> {
    match target {
        Target::Instrument(param) => track.synth_params.get_mut(param),
        Target::Effect { slot, param } => track.fx_chain.get_mut(slot)?.params.get_mut(param),
        Target::Volume | Target::Pan | Target::Send(_) => None,
    }
}

/// What the engine is told for the LFO in place `slot` on `track`: the
/// LFO on its control, the control's setting and its travel. `None` while
/// the control is not one an LFO can move — an instrument swapped for
/// another, an effect not built, a plugin control gone — when the LFO is
/// kept but does nothing.
#[must_use]
///
/// The setting is read where the LFO's place says, which is where the
/// mirror holds it until a rebuild has found the control (see
/// [`put_bases`]); the engine is told the control where it is now.
pub fn spec(track: &TrackState, slot: usize) -> Option<LfoSpec> {
    let lfo = *track.lfos.get(slot)?;
    let target = resolved(track, slot)?;
    Some(LfoSpec { lfo: Lfo { target, ..lfo }, base: base(track, lfo.target)?, taper: taper(track, target).ok()? })
}

/// Whether the LFO in place `slot` is doing anything: its control is there
/// and can carry it, and, on a plugin, the plugin is playing. One that is
/// not is drawn red.
#[must_use]
pub fn is_live(track: &TrackState, slot: usize) -> bool {
    let Some(lfo) = track.lfos.get(slot) else { return false };
    let plugin_silent = match lfo.target {
        Target::Instrument(_) => track.instrument_type.and_then(InstrumentType::plugin).is_some()
            && crate::plugins::slot_is_silent(track.plugin.as_ref()),
        Target::Effect { slot, .. } => track.fx_chain.get(slot).is_some_and(|fx| {
            fx.fx_type.plugin().is_some() && crate::plugins::slot_is_silent(fx.plugin.as_ref())
        }),
        Target::Volume | Target::Pan | Target::Send(_) => false,
    };
    !plugin_silent && spec(track, slot).is_some()
}

/// The command that sets an instrument's or an effect's control to
/// `value`; nothing for the strip, whose values the engine reads.
#[must_use]
pub fn setting_command(track: &TrackState, target: Target, value: f32) -> Option<MixerCommand> {
    let track_id = track.mixer_id?;
    match target {
        Target::Instrument(param_index) => Some(MixerCommand::SetParameter { track_id, param_index, value }),
        Target::Effect { slot, param } => {
            Some(MixerCommand::SetFxParam { target: FxTarget::Track(track_id), slot, param, value })
        }
        Target::Volume | Target::Pan | Target::Send(_) => None,
    }
}

/// The engine's commands for LFO place `slot` on `track`: an instrument's or
/// an effect's control set to its setting first — a plugin rebuilt from a
/// state saved mid-swing holds wherever the swing was, and a plugin that
/// takes modulation swings around the value it holds — then the LFO, or
/// nothing in its place. While the track's instrument slot is `lent` to
/// another instrument (a sampler's source mode), an LFO on an instrument
/// control waits: the controls of that number are the other instrument's.
pub fn place_commands(track: &TrackState, slot: usize, lent: bool, out: &mut Vec<MixerCommand>) {
    let Some(track_id) = track.mixer_id else { return };
    let spec = spec(track, slot).filter(|s| !(lent && matches!(s.lfo.target, Target::Instrument(_))));
    if let Some(command) = spec.and_then(|s| setting_command(track, s.lfo.target, s.base)) {
        out.push(command);
    }
    out.push(MixerCommand::SetLfo { track_id, slot, spec });
}

/// Every LFO the track carries, for a build: what a fresh engine track
/// needs, which holds none.
pub fn commands(track: &TrackState, out: &mut Vec<MixerCommand>) {
    for (slot, _) in track.lfos.iter() {
        place_commands(track, slot, false, out);
    }
}

/// The LFOs on a track's instrument controls, once its slot has been given
/// `playing`: told again when that is the track's own instrument — its
/// panel was just replayed into it — and waiting while the slot is lent to
/// another, as a sampler's source mode lends it. The engine let go of them
/// when the instrument was replaced.
pub fn after_instrument(track: &TrackState, playing: InstrumentType, out: &mut Vec<MixerCommand>) {
    let lent = track.instrument_type != Some(playing);
    for (slot, _) in track.lfos.iter().filter(|(_, lfo)| matches!(lfo.target, Target::Instrument(_))) {
        place_commands(track, slot, lent, out);
    }
}

/// All eight places, held or not, for an engine track that may hold LFOs
/// the mirror no longer has: after an undo. `lent` as for
/// [`place_commands`].
pub fn resync(track: &TrackState, lent: bool, out: &mut Vec<MixerCommand>) {
    for slot in 0..MAX_LFOS {
        place_commands(track, slot, lent, out);
    }
}

/// The controls `before` had LFOs on and `track` no longer has, each set
/// back to the mirror's value: what the engine let go of them at may be a
/// setting the mirror has since moved on from. `lent` as for
/// [`place_commands`]: a lent slot's controls are not the track's to set.
pub fn released(before: &Lfos, track: &TrackState, lent: bool, out: &mut Vec<MixerCommand>) {
    for (_, lfo) in before.iter() {
        let waits = lent && matches!(lfo.target, Target::Instrument(_));
        if !waits && track.lfos.slot_of(lfo.target).is_none() {
            out.extend(base(track, lfo.target).and_then(|value| setting_command(track, lfo.target, value)));
        }
    }
}

/// The control an LFO on a strip control turns; `None` for the channel
/// EQ's knobs, which no LFO reaches yet.
#[must_use]
pub fn strip_target(mix: Mix) -> Option<Target> {
    match mix {
        Mix::Volume => Some(Target::Volume),
        Mix::Pan => Some(Target::Pan),
        Mix::Send(slot) => Some(Target::Send(slot)),
        Mix::Eq(_) => None,
    }
}

/// What the player calls `target` on `track`: `cutoff`, `rvb mix`,
/// `eq3 freq`, `pan`.
#[must_use]
pub fn name(track: &TrackState, target: Target) -> String {
    match target {
        Target::Instrument(param) => track
            .instrument_type
            .and_then(|i| crate::param_names::control_name(i, &track.synth_params, param))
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
        Target::Send(slot) => format!("send {}", crate::state::returns::slot_letter(slot).to_ascii_lowercase()),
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
