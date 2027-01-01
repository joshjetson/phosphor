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

use crate::plugins::PluginId;
use crate::state::channel_eq::EqKnob;
use crate::state::returns::slot_letter;
use crate::state::InstrumentType;

/// A control on the selected track's strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mix {
    Volume,
    Pan,
    /// The send into a return, by the return's slot — an identity, so a
    /// knob or an LFO on the reverb's send stays on it when another return
    /// is deleted and the letters move.
    Send(phosphor_core::fx::ReturnSlot),
    /// One of the channel EQ's knobs, as the mixer turns it.
    Eq(EqKnob),
}

/// A switch: one press, one action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    PlayPause,
    Stop,
    Record,
    /// Space+K: keep what was just played.
    Keep,
    Loop,
    Metronome,
    NextTrack,
    PreviousTrack,
    /// The selected Dream Synth's next patch in its bank: a footswitch
    /// walking a set list.
    NextPatch,
    PreviousPatch,
    /// Layer `n` (from nought) of the selected Dream Synth holds its notes,
    /// or lets them go: a pad held under one hand from a footswitch.
    LayerHold(u8),
}

/// What the layers' holds are kept under, and read as.
const HOLD_KEYS: [&str; 4] = ["dream-layer-1-hold", "dream-layer-2-hold", "dream-layer-3-hold", "dream-layer-4-hold"];
const HOLD_LABELS: [&str; 4] = ["Dream layer 1 hold", "Dream layer 2 hold", "Dream layer 3 hold", "Dream layer 4 hold"];

/// What a learned control does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Control `param` of the panel, on whichever track is selected while it
    /// has this instrument.
    Instrument { instrument: InstrumentType, param: usize },
    /// Control `param` of a hosted plugin — the plugin's own id for it, not
    /// its place on the panel, so a plugin update that reorders its controls
    /// keeps every knob on the control it was taught — on the selected
    /// track: its instrument when that is the plugin, else the first insert
    /// that holds it.
    Plugin { plugin: PluginId, param: u32 },
    Mix(Mix),
    Button(Button),
}

impl Mix {
    /// The controls the learn list always shows: the strip's own, and the
    /// sends into the two returns every new song opens with.
    pub(crate) const ALL: [Self; 4] =
        [Self::Volume, Self::Pan, Self::Send(phosphor_core::fx::ReturnSlot::at(0)), Self::Send(phosphor_core::fx::ReturnSlot::at(1))];

    /// The word it is kept under — in the MIDI map, and in a song's LFOs:
    /// `send-a` for slot one, as it always was, up to `send-h`.
    pub(crate) fn key(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Volume => "volume".into(),
            Self::Pan => "pan".into(),
            Self::Send(slot) => format!("send-{}", slot_letter(slot).to_ascii_lowercase()).into(),
            Self::Eq(knob) => format!("eq-{}", knob.label().to_ascii_lowercase()).into(),
        }
    }

    /// [`Mix::key`] read back.
    pub(crate) fn from_key(word: &str) -> Option<Self> {
        match word {
            "volume" => Some(Self::Volume),
            "pan" => Some(Self::Pan),
            _ if word.starts_with("eq-") => {
                EqKnob::ALL.into_iter().find(|k| word[3..].eq_ignore_ascii_case(k.label())).map(Self::Eq)
            }
            _ => {
                let &[letter] = word.strip_prefix("send-")?.as_bytes() else { return None };
                let index = usize::from(letter.checked_sub(b'a')?);
                Some(Self::Send(phosphor_core::fx::ReturnSlot::new(index)?))
            }
        }
    }

    fn label(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Volume => "track volume".into(),
            Self::Pan => "track pan".into(),
            Self::Send(slot) => format!("track send {}", slot_letter(slot)).into(),
            Self::Eq(knob) => format!("track EQ {}", knob.label()).into(),
        }
    }
}

impl Button {
    const ALL: [Self; 14] = [
        Self::PlayPause,
        Self::Stop,
        Self::Record,
        Self::Keep,
        Self::Loop,
        Self::Metronome,
        Self::NextTrack,
        Self::PreviousTrack,
        Self::NextPatch,
        Self::PreviousPatch,
        Self::LayerHold(0),
        Self::LayerHold(1),
        Self::LayerHold(2),
        Self::LayerHold(3),
    ];

    fn key(self) -> &'static str {
        match self {
            Self::PlayPause => "play",
            Self::Stop => "stop",
            Self::Record => "record",
            Self::Keep => "keep",
            Self::Loop => "loop",
            Self::Metronome => "metronome",
            Self::NextTrack => "next-track",
            Self::PreviousTrack => "previous-track",
            Self::NextPatch => "next-dream-patch",
            Self::PreviousPatch => "previous-dream-patch",
            Self::LayerHold(layer) => HOLD_KEYS[usize::from(layer).min(HOLD_KEYS.len() - 1)],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "play / pause",
            Self::Stop => "stop",
            Self::Record => "record",
            Self::Keep => "keep what you played",
            Self::Loop => "loop on / off",
            Self::Metronome => "metronome",
            Self::NextTrack => "next track",
            Self::PreviousTrack => "previous track",
            Self::NextPatch => "next Dream patch",
            Self::PreviousPatch => "previous Dream patch",
            Self::LayerHold(layer) => HOLD_LABELS[usize::from(layer).min(HOLD_LABELS.len() - 1)],
        }
    }
}

impl Target {
    /// Every target that is not an instrument's: the rows the list always
    /// shows, learned or not.
    pub const FIXED: [Self; 18] = [
        Self::Button(Button::ALL[0]),
        Self::Button(Button::ALL[1]),
        Self::Button(Button::ALL[2]),
        Self::Button(Button::ALL[3]),
        Self::Button(Button::ALL[4]),
        Self::Button(Button::ALL[5]),
        Self::Button(Button::ALL[6]),
        Self::Button(Button::ALL[7]),
        Self::Button(Button::ALL[8]),
        Self::Button(Button::ALL[9]),
        Self::Button(Button::ALL[10]),
        Self::Button(Button::ALL[11]),
        Self::Button(Button::ALL[12]),
        Self::Button(Button::ALL[13]),
        Self::Mix(Mix::ALL[0]),
        Self::Mix(Mix::ALL[1]),
        Self::Mix(Mix::ALL[2]),
        Self::Mix(Mix::ALL[3]),
    ];

    /// Whose panel the control is on — an instrument, or a plugin, as the
    /// instrument entry it would be — when it is on one. A knob keeps one
    /// control per owner.
    #[must_use]
    pub fn panel_owner(self) -> Option<InstrumentType> {
        match self {
            Self::Instrument { instrument, .. } => Some(instrument),
            Self::Plugin { plugin, .. } => Some(InstrumentType::Plugin(plugin)),
            Self::Mix(_) | Self::Button(_) => None,
        }
    }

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
            Self::Plugin { plugin, param } => {
                let name = crate::plugins::layout(plugin)
                    .and_then(|layout| layout.index_of(param).map(|index| layout.params[index].name.clone()))
                    .unwrap_or_else(|| format!("control {param}"));
                format!("{} {name}", crate::plugins::name(plugin))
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
            Self::Plugin { plugin, param } => format!("plugin/{}/{param}", plugin_word(plugin).unwrap_or_default()),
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
            ("plugin", word) => Self::Plugin { plugin: plugin_from_word(word)?, param: parts.next()?.parse().ok()? },
            ("mix", name) => Self::Mix(Mix::from_key(name)?),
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
pub(crate) fn instrument_word(instrument: InstrumentType) -> String {
    match instrument.plugin().and_then(plugin_word) {
        Some(word) => format!("plugin:{word}"),
        None => crate::session::instrument_key(instrument).into_owned(),
    }
}

/// [`instrument_word`] read back: a built-in, or a plugin by its identity.
pub(crate) fn instrument_from_word(word: &str) -> Option<InstrumentType> {
    match word.strip_prefix("plugin:") {
        Some(rest) => plugin_from_word(rest).map(InstrumentType::Plugin),
        None => crate::session::parse_instrument_type(word),
    }
}

/// A plugin by its standard and its own id: `clap:com.u-he.diva`.
fn plugin_word(plugin: PluginId) -> Option<String> {
    match crate::plugins::origin(plugin)? {
        crate::plugins::Origin::Plugin(plugin) => Some(format!("{}:{}", plugin.format.key(), plugin.id)),
        crate::plugins::Origin::Unknown(_) => None,
    }
}

/// [`plugin_word`] read back, whether or not the plugin is installed — the
/// map belongs to the player, and a plugin that comes back next week should
/// find its knobs still learned.
fn plugin_from_word(word: &str) -> Option<PluginId> {
    use crate::plugins::{Format, Origin, PluginRef};
    let (format, id) = word.split_once(':')?;
    let plugin = PluginRef {
        format: Format::from_key(format)?,
        id: id.to_string(),
        name: String::new(),
        vendor: String::new(),
        version: String::new(),
        path: std::path::PathBuf::new(),
        instrument: true,
    };
    Some(crate::plugins::intern(Origin::Plugin(plugin)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_control_is_learned_by_the_plugins_own_ids() {
        let plugin = plugin_from_word("vst3:0123456789ABCDEF0123456789ABCDEF").unwrap();
        let target = Target::Plugin { plugin, param: 4_000_000_001 };
        assert_eq!(target.key(), "plugin/vst3:0123456789ABCDEF0123456789ABCDEF/4000000001");
        assert_eq!(Target::from_key(&target.key()), Some(target));
        assert_eq!(target.panel_owner(), Some(InstrumentType::Plugin(plugin)));
        assert_eq!(Target::from_key("plugin/au:x/1"), None, "not a format this build hosts");
        assert_eq!(Target::from_key("plugin/clap:x/-1"), None, "an id is never negative");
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
