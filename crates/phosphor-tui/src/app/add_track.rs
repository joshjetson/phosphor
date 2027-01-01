//! App methods: adding a track from the add browser — an instrument on a
//! chosen patch, a kit, an audio track, a sequencer, a plugin or a group —
//! where the player is, as one undo step.
//!
//! The track is made the way a session load makes one, then moved to its
//! landing (see `phosphor_app::state::add_browser::landing`), given its
//! patch, and only then put on the undo stack: undo takes it away whole and
//! redo brings it back there, on that patch.

use super::*;
use super::plugin_ops::plugin_failed;
use crate::state::undo::StateSlice;
use phosphor_app::state::add_browser::{Landing, Pick};

impl App {
    /// Enter in the browser, or `1`–`4`: add `pick`. A plugin is noted and
    /// loaded on the next frame, under a "loading" message. One that is no
    /// longer installed adds nothing, and says so — a dead red track from
    /// one key press would be a mess to undo.
    pub(crate) fn add_pick(&mut self, pick: Pick) {
        if !pick.is_available() {
            let name = phosphor_app::state::elide_right(&pick.label(), 24);
            return self.flash(format!("{name} isn't installed \u{b7} rescan from Plugins"));
        }
        self.nav.instrument_modal.close();
        match pick {
            Pick::Group => self.group_selection(),
            Pick::Return => {
                self.add_return();
            }
            // Remembered once it has loaded — see `load_waiting_plugin`.
            Pick::Sound { instrument: InstrumentType::Plugin(id), .. } => self.pick_plugin(id, true),
            Pick::AudioTrack => {
                self.add_audio_track_undoable();
                self.nav.instrument_modal.prefs.remember(pick);
            }
            Pick::Sound { instrument, patch } => {
                self.add_instrument_track(instrument, patch.map_or(NewSound::First, NewSound::Patch));
                self.nav.instrument_modal.prefs.remember(pick);
            }
        }
    }

    /// A favourite preset of an instrument the track is not: a new track
    /// after this one, playing it — one undo step, as any add is.
    pub(crate) fn add_preset_track(&mut self, instrument: InstrumentType, name: &str) {
        if let Some(id) = instrument.plugin().filter(|&id| !phosphor_app::plugins::is_installed(id)) {
            return self.flash(plugin_failed(id));
        }
        self.add_instrument_track(instrument, NewSound::Preset(name));
    }

    /// A favourite Dream patch, the track not a Dream Synth: a new Dream
    /// track after this one, playing it — one undo step, as any add is.
    pub(crate) fn add_dream_track(&mut self, at: phosphor_app::dream::library::Place) {
        self.add_instrument_track(InstrumentType::Dream, NewSound::Dream(at));
    }

    /// [`App::create_audio_track`], as the player's own act from Space A:
    /// the input opens if it is not open yet, a computer's own mic and
    /// speakers start with monitoring off and say why, and the new track
    /// lands after the selected one, as one undo step.
    pub(crate) fn add_audio_track_undoable(&mut self) {
        let landing = self.nav.new_track_landing();
        let (idx, heard) = self.new_audio_track(landing);
        self.push_add_step(idx);
        self.say_audio_track(heard, "audio track armed on in1 \u{b7} R records");
    }

    /// A new audio track at `landing`, armed on input 1, the input opened
    /// if it is not open yet, monitoring on unless a computer's own mic
    /// would hear its own speakers. Answers its row, and what can be heard
    /// of it, for [`Self::say_audio_track`]. Takes no undo step: its
    /// caller makes the one the player's act is.
    pub(crate) fn new_audio_track(&mut self, landing: Landing) -> (usize, Heard) {
        let has_input = self.ensure_input();
        self.create_audio_track();
        let idx = self.land(landing);
        let risk = self.nav.audio_setup.feedback_risk();
        if let Some(track) = self.nav.tracks.get_mut(idx) {
            track.monitor = risk.is_none();
            track.sync_to_audio();
        }
        (idx, Heard { risk, has_input })
    }

    /// What a new audio track says: why monitoring is off, or `ready`, or
    /// why there is no input — a refusal to open has said so already; no
    /// audio at all says so here.
    pub(crate) fn say_audio_track(&mut self, heard: Heard, ready: &str) {
        match (heard.risk, heard.has_input) {
            (Some(reason), _) => self.flash(reason),
            (None, true) => self.flash(ready),
            (None, false) => {
                if self.input_handoff.is_none() {
                    let why = self.nav.audio_setup.no_input.clone().unwrap_or_default();
                    self.flash(phosphor_app::state::elide_right(&format!("audio track added \u{b7} no input: {why}"), 60));
                }
            }
        }
    }

    /// [`App::create_instrument_track`], as the player's own act, on its
    /// first sound. Session load and undo's rebuilds call the plain
    /// version — their tracks are not new work, and a load that pushed one
    /// "add track" per session track would bury the player's history under
    /// it.
    pub(crate) fn create_instrument_track_undoable(&mut self, instrument: InstrumentType) {
        self.add_instrument_track(instrument, NewSound::First);
    }

    /// Enter on one of the player's own kits: a Drum Rack playing it, the
    /// way the kit knob past the machines plays one.
    pub(crate) fn add_user_kit_track(&mut self, index: usize) {
        let Some(kit) = self.nav.kit_library.get(index).cloned() else { return };
        self.nav.instrument_modal.close();
        self.add_instrument_track(InstrumentType::DrumRack, NewSound::Kit(kit));
        self.reconcile_user_kits();
    }

    /// An instrument track after the selected one, on `sound`: armed, the
    /// panel showing, one undo step.
    fn add_instrument_track(&mut self, instrument: InstrumentType, sound: NewSound) {
        let landing = self.nav.new_track_landing();
        // A plugin takes its state when it is made, so a preset that keeps
        // one is read before the track is.
        let preset_plugin = match &sound {
            NewSound::Preset(name) if instrument.plugin().is_some() => self.preset_plugin_slot(instrument, name),
            _ => None,
        };
        self.create_instrument_track_with(instrument, preset_plugin.as_ref());
        let made = self.nav.track_cursor;
        // A plugin that would not load is not a new track: the player
        // picked a sound, and a silent red lane is not one. Taken straight
        // back out, and the reason said.
        if let Some(id) = instrument.plugin().filter(|&id| phosphor_app::plugins::is_missing(id)) {
            self.remove_track(made);
            self.flash(plugin_failed(id));
            return;
        }
        let idx = self.land(landing);
        // A Dream Synth starts on the patch asked for, or the first of the
        // player's banks.
        if instrument == InstrumentType::Dream {
            let at = match &sound {
                NewSound::Dream(at) => Some(*at),
                _ => None,
            };
            self.dream_track_added(idx, at);
        }
        let preset_name = match sound {
            NewSound::Preset(name) => Some(name),
            _ => None,
        };
        match sound {
            NewSound::Preset(name) => {
                // Refused — a panel that has changed since — is no track:
                // the reason is said, and nothing is left behind.
                if !self.lay_preset_on_new(idx, name) {
                    self.remove_track(idx);
                    return;
                }
            }
            NewSound::Kit(kit) => {
                if let Some(track) = self.nav.tracks.get_mut(idx) {
                    track.kit = Some(kit);
                }
            }
            NewSound::Dream(_) => {}
            NewSound::First | NewSound::Patch(_) => {
                // An instrument row adds on the first patch, the one the
                // card names, rather than on whatever the panel's defaults
                // happen to be.
                let patch = match sound {
                    NewSound::Patch(patch) => Some(patch),
                    _ => phosphor_app::state::add_browser::catalog::first_patch(instrument),
                };
                if let Some(sound) = patch.and_then(|p| phosphor_app::factory::sound(instrument, p)) {
                    if let Some(track) = self.nav.tracks.get_mut(idx) {
                        track.synth_params = sound.params;
                    }
                    self.push_params_to_audio(idx);
                }
            }
        }
        let late = instrument.plugin().and_then(|_| {
            use phosphor_app::plugins::latency;
            let track = self.nav.tracks.get(idx)?;
            latency::words(latency::of_slot(track.plugin.as_ref()), self.nav.sample_rate)
        });
        self.push_add_step(idx);
        if let Some(late) = late {
            let name = phosphor_app::state::elide_right(&instrument.label(), 20);
            self.flash(format!("{name}: {late}, the mix kept in time"));
        } else if let Some(name) = preset_name {
            let synth = phosphor_app::state::elide_right(&instrument.label(), 16);
            let name = phosphor_app::state::elide_right(name, 24);
            self.flash(format!("added {synth}: {name} \u{00b7} u undoes"));
        }
    }

    /// The track just made (at the cursor, before the buses) moved to its
    /// landing, and told to the engine's group when it joins one. Answers
    /// its row.
    pub(crate) fn land(&mut self, landing: Landing) -> usize {
        let made = self.nav.track_cursor;
        let idx = self.nav.land_new_track(made, landing);
        if let (Some(group), Some(track_id)) = (landing.group, self.nav.tracks.get(idx).and_then(|t| t.mixer_id)) {
            let _ = self.engine.shared.mixer_command_tx.send(MixerCommand::SetGroup { track_id, group: Some(group) });
        }
        idx
    }

}

/// The sound a new instrument track starts on.
pub(crate) enum NewSound<'a> {
    /// The instrument's first factory patch, the one its card names.
    First,
    /// A factory patch, by its place in the bank.
    Patch(usize),
    /// One of the player's own drum kits, on a Drum Rack.
    Kit(Arc<phosphor_app::kits::UserKit>),
    /// One of the player's own presets, by name.
    Preset(&'a str),
    /// One of the player's Dream patches, where it is in the library.
    Dream(phosphor_app::dream::library::Place),
}

/// What can be heard of a new audio track: why its monitoring is off, if
/// it is, and whether an input is open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Heard {
    pub(crate) risk: Option<&'static str>,
    pub(crate) has_input: bool,
}

impl App {
    /// The one undo step a new track is: none before, the track after.
    fn push_add_step(&mut self, idx: usize) {
        self.push_new_track_step(idx, "add track");
    }

    /// [`App::push_add_step`] under `label`: for a track made and filled
    /// in one go — a sampler with a chop landed on it — so one `u` takes
    /// the whole of it.
    pub(crate) fn push_new_track_step(&mut self, idx: usize, label: &'static str) {
        let Some(track) = self.nav.tracks.get(idx) else { return };
        let saved = Box::new(track.clone());
        self.nav.push_undo_step(
            StateSlice::Track { track_idx: idx, track: None },
            StateSlice::Track { track_idx: idx, track: Some(saved) },
            label,
        );
    }

    /// A Sampler track after the selected one, called `name`, for a chop
    /// to land on (see `audio_chop`, which gives it its undo step) —
    /// wearing the strip and inserts of the track whose mixer id is
    /// `like`, when it is a chop of that track's clip, so the slices sound
    /// through them as the part did (see `phosphor_app::bounce::take_strip`).
    /// Answers its row.
    pub(crate) fn add_sampler_for_chop(&mut self, name: &str, like: Option<usize>) -> usize {
        let landing = self.nav.new_track_landing();
        self.create_instrument_track_with(InstrumentType::Sampler, None);
        let idx = self.land(landing);
        if let Some(track) = self.nav.tracks.get_mut(idx) {
            track.name = name.to_string();
        }
        let source = like.and_then(|id| self.nav.tracks.iter().find(|t| t.mixer_id == Some(id)));
        let (Some(made), Some(source)) = (self.nav.tracks.get(idx), source) else { return idx };
        // Built again from what it is to be, as a duplicate is: the engine
        // is handed the chain, the strip and their lanes in one build.
        let mut worn = made.clone();
        phosphor_app::bounce::take_strip(&mut worn, source, true);
        self.remove_track_quietly(idx);
        self.materialize_track(idx, &worn);
        idx
    }
}
