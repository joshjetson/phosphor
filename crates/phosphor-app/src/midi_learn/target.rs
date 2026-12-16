//! What a learned control can do.
//!
//! Three kinds of thing, and they all follow the player rather than a fixed
//! place in the song:
//!
//! * an instrument's control — "cutoff on the Prophet-6" — which moves the
//!   cutoff of whichever Prophet-6 is on the selected track;
//! * the selected track's volume, pan and two sends;
//! * the transport's switches, and a step to the next or previous track.
//!
//! The first two are knobs; the switches are buttons, pressed by a pad, a
//! key, or a button that sends a control change.

use crate::state::InstrumentType;

/// A control on the selected track's strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mix {
    Volume,
    Pan,
    SendA,
    SendB,
}

/// A switch: one press, one action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    PlayPause,
    Stop,
    Record,
    Loop,
    Metronome,
    NextTrack,
    PreviousTrack,
}

/// What a learned control does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Control `param` of the panel, on whichever track is selected while it
    /// has this instrument.
    Instrument { instrument: InstrumentType, param: usize },
    Mix(Mix),
    Button(Button),
}

impl Mix {
    const ALL: [Self; 4] = [Self::Volume, Self::Pan, Self::SendA, Self::SendB];

    fn key(self) -> &'static str {
        match self {
            Self::Volume => "volume",
            Self::Pan => "pan",
            Self::SendA => "send-a",
            Self::SendB => "send-b",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Volume => "track volume",
            Self::Pan => "track pan",
            Self::SendA => "track send A",
            Self::SendB => "track send B",
        }
    }
}

impl Button {
    const ALL: [Self; 7] = [
        Self::PlayPause,
        Self::Stop,
        Self::Record,
        Self::Loop,
        Self::Metronome,
        Self::NextTrack,
        Self::PreviousTrack,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::PlayPause => "play",
            Self::Stop => "stop",
            Self::Record => "record",
            Self::Loop => "loop",
            Self::Metronome => "metronome",
            Self::NextTrack => "next-track",
            Self::PreviousTrack => "previous-track",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "play / pause",
            Self::Stop => "stop",
            Self::Record => "record",
            Self::Loop => "loop on / off",
            Self::Metronome => "metronome",
            Self::NextTrack => "next track",
            Self::PreviousTrack => "previous track",
        }
    }
}

impl Target {
    /// Every target that is not an instrument's: the rows the list always
    /// shows, learned or not.
    pub const FIXED: [Self; 11] = [
        Self::Button(Button::ALL[0]),
        Self::Button(Button::ALL[1]),
        Self::Button(Button::ALL[2]),
        Self::Button(Button::ALL[3]),
        Self::Button(Button::ALL[4]),
        Self::Button(Button::ALL[5]),
        Self::Button(Button::ALL[6]),
        Self::Mix(Mix::ALL[0]),
        Self::Mix(Mix::ALL[1]),
        Self::Mix(Mix::ALL[2]),
        Self::Mix(Mix::ALL[3]),
    ];

    /// Pressed rather than turned.
    #[must_use]
    pub fn is_button(self) -> bool {
        matches!(self, Self::Button(_))
    }

    /// How the player reads it: "Prophet-6 cutoff", "track volume".
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Instrument { instrument, param } => {
                let name = crate::preset::param_names(instrument)
                    .get(param)
                    .map_or_else(|| format!("control {}", param + 1), str::to_string);
                format!("{} {name}", instrument.label())
            }
            Self::Mix(mix) => mix.label().to_string(),
            Self::Button(button) => button.label().to_string(),
        }
    }

    /// The name it is kept under in the map's file — stable words rather
    /// than positions, so reordering an enum never rebinds a knob.
    #[must_use]
    pub fn key(self) -> String {
        match self {
            Self::Instrument { instrument, param } => format!("instrument/{}/{param}", instrument_word(instrument)),
            Self::Mix(mix) => format!("mix/{}", mix.key()),
            Self::Button(button) => format!("button/{}", button.key()),
        }
    }

    /// [`Target::key`] read back. `None` for a name this version does not
    /// know — a file written by a newer one.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        let mut parts = key.split('/');
        let target = match (parts.next()?, parts.next()?) {
            ("instrument", instrument) => {
                let instrument = instrument_from_word(instrument)?;
                let param = parts.next()?.parse().ok()?;
                Self::Instrument { instrument, param }
            }
            ("mix", name) => Self::Mix(Mix::ALL.into_iter().find(|m| m.key() == name)?),
            ("button", name) => Self::Button(Button::ALL.into_iter().find(|b| b.key() == name)?),
            _ => return None,
        };
        parts.next().is_none().then_some(target)
    }
}

/// The word an instrument is learned under. A built-in's session key; a
/// plugin's format and own id — `plugin:clap:com.u-he.diva` — because a
/// knob learned on one plugin must not turn the same-numbered control on
/// every other one.
fn instrument_word(instrument: InstrumentType) -> String {
    use crate::plugins::Origin;
    match instrument.plugin().and_then(crate::plugins::origin) {
        Some(Origin::Plugin(plugin)) => format!("plugin:{}:{}", plugin.format.key(), plugin.id),
        _ => crate::session::instrument_key(instrument).into_owned(),
    }
}

/// [`instrument_word`] read back: a built-in, or a plugin by its identity
/// whether or not it is installed — the map belongs to the player, and a
/// plugin that comes back next week should find its knobs still learned.
fn instrument_from_word(word: &str) -> Option<InstrumentType> {
    use crate::plugins::{Format, Origin, PluginRef};
    let Some(rest) = word.strip_prefix("plugin:") else {
        return crate::session::parse_instrument_type(word);
    };
    let (format, id) = rest.split_once(':')?;
    let plugin = PluginRef {
        format: Format::from_key(format)?,
        id: id.to_string(),
        name: String::new(),
        vendor: String::new(),
        version: String::new(),
        path: std::path::PathBuf::new(),
        instrument: true,
    };
    Some(InstrumentType::Plugin(crate::plugins::intern(Origin::Plugin(plugin))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_control_is_learned_by_the_plugins_own_id() {
        let target = Target::Instrument { instrument: instrument_from_word("plugin:clap:test.learn.synth").unwrap(), param: 3 };
        assert_eq!(target.key(), "instrument/plugin:clap:test.learn.synth/3");
        assert_eq!(Target::from_key(&target.key()), Some(target));
        assert_eq!(Target::from_key("instrument/plugin:au:x/1"), None, "not a format this build hosts");
    }

    #[test]
    fn every_target_survives_its_own_name() {
        let mut all = Target::FIXED.to_vec();
        all.push(Target::Instrument { instrument: InstrumentType::Prophet6, param: 7 });
        all.push(Target::Instrument { instrument: InstrumentType::DrumRack, param: 0 });
        for target in all {
            assert_eq!(Target::from_key(&target.key()), Some(target), "{}", target.key());
        }
    }

    #[test]
    fn a_name_from_somewhere_else_is_nothing() {
        for key in ["", "mix", "mix/fader", "button/eject", "instrument/kazoo/1", "instrument/dx7/x", "mix/pan/extra"] {
            assert_eq!(Target::from_key(key), None, "{key}");
        }
    }

    #[test]
    fn an_instrument_control_reads_by_its_panel_name() {
        let target = Target::Instrument { instrument: InstrumentType::Prophet6, param: 0 };
        let names = crate::preset::param_names(InstrumentType::Prophet6);
        let first = names.get(0).expect("a first control");
        assert_eq!(target.label(), format!("Prophet-6 {first}"));
    }
}
