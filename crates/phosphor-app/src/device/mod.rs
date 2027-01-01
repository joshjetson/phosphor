//! How a device is shown: its controls grouped into sections, the pictures
//! its sound is drawn from, and — for the devices that have one — whether
//! the player sees its face or its panel.
//!
//! # Face or panel
//!
//! A *face* is one picture as big as the pane can hold, with eight knobs
//! under it and the device's sections as pages: the way a hardware box with
//! a screen and eight encoders shows a device. A *panel* shows every
//! control at once, grouped, with the pictures smaller. The face is for
//! playing a sound, the panel for reading the whole of it.
//!
//! Only the devices whose picture explains the sound have a face — the
//! subtractive synths, the DX7, the organ (its drawbars), the EQ, the
//! compressor, the reverb and the delay ([`FaceDevice`]). They open on it;
//! `v` swaps to the panel and back,
//! and which one a kind of device opens on is remembered on this machine,
//! not in the song: it is how a player likes to look, not part of the music.

pub mod env_picture;
pub mod organ;
pub mod pictures;
pub mod sections;
pub mod typed;

use crate::state::{FxType, InstrumentType};

/// A device that has a face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceDevice {
    Synth,
    Juno60,
    Juno106,
    Jupiter8,
    Odyssey,
    LittlePhatty,
    Prophet6,
    Teo5,
    Dx7,
    Eq,
    Compressor,
    Reverb,
    Delay,
    B3,
    Cs80,
    Wavetable,
}

impl FaceDevice {
    pub const ALL: [Self; 16] = [
        Self::Synth,
        Self::Juno60,
        Self::Juno106,
        Self::Jupiter8,
        Self::Odyssey,
        Self::LittlePhatty,
        Self::Prophet6,
        Self::Teo5,
        Self::Dx7,
        Self::Eq,
        Self::Compressor,
        Self::Reverb,
        Self::Delay,
        Self::B3,
        Self::Cs80,
        Self::Wavetable,
    ];

    /// The instrument's face, if it has one.
    #[must_use]
    pub fn of_instrument(instrument: InstrumentType) -> Option<Self> {
        Some(match instrument {
            InstrumentType::Synth => Self::Synth,
            InstrumentType::Juno60 => Self::Juno60,
            InstrumentType::Juno106 => Self::Juno106,
            InstrumentType::Jupiter8 => Self::Jupiter8,
            InstrumentType::Odyssey => Self::Odyssey,
            InstrumentType::LittlePhatty => Self::LittlePhatty,
            InstrumentType::Prophet6 => Self::Prophet6,
            InstrumentType::Teo5 => Self::Teo5,
            InstrumentType::DX7 => Self::Dx7,
            InstrumentType::B3 => Self::B3,
            InstrumentType::Cs80 => Self::Cs80,
            InstrumentType::Wavetable => Self::Wavetable,
            _ => return None,
        })
    }

    /// The effect's face, if it has one.
    #[must_use]
    pub fn of_effect(fx: FxType) -> Option<Self> {
        Some(match fx {
            FxType::Eq => Self::Eq,
            FxType::Compressor => Self::Compressor,
            FxType::Reverb => Self::Reverb,
            FxType::Delay => Self::Delay,
            _ => return None,
        })
    }

    /// The word the preference file keeps it under. Never changed once
    /// shipped: a renamed word forgets the player's choice.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Synth => "synth",
            Self::Juno60 => "juno60",
            Self::Juno106 => "juno106",
            Self::Jupiter8 => "jupiter8",
            Self::Odyssey => "odyssey",
            Self::LittlePhatty => "phatty",
            Self::Prophet6 => "prophet6",
            Self::Teo5 => "teo5",
            Self::Dx7 => "dx7",
            Self::Eq => "eq",
            Self::Compressor => "comp",
            Self::Reverb => "reverb",
            Self::Delay => "delay",
            Self::B3 => "b3",
            Self::Cs80 => "cs80",
            Self::Wavetable => "wavetable",
        }
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// Which face devices the player has switched to their panel: a bit each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceViews {
    panel: u16,
}

/// The preference's name in `config.json`.
pub const VIEWS_PREF: &str = "device_panels";

impl DeviceViews {
    /// Whether `device` shows its face (the default) rather than its panel.
    #[must_use]
    pub fn shows_face(self, device: FaceDevice) -> bool {
        self.panel & device.bit() == 0
    }

    /// Swap `device` between face and panel, answering whether it shows its
    /// face now.
    pub fn toggle(&mut self, device: FaceDevice) -> bool {
        self.panel ^= device.bit();
        self.shows_face(device)
    }

    /// Show `device` as its face or its panel.
    pub fn set_face(&mut self, device: FaceDevice, face: bool) {
        if face {
            self.panel &= !device.bit();
        } else {
            self.panel |= device.bit();
        }
    }

    /// The preference as kept: the words of the devices shown as panels.
    #[must_use]
    pub fn to_pref(self) -> serde_json::Value {
        FaceDevice::ALL.iter().filter(|d| !self.shows_face(**d)).map(|d| d.key()).collect::<Vec<_>>().into()
    }

    /// The preference as read. A word this build does not know is passed
    /// over, so a newer build's choices never stop an older one starting.
    #[must_use]
    pub fn from_pref(value: Option<&serde_json::Value>) -> Self {
        let mut views = Self::default();
        let Some(words) = value.and_then(serde_json::Value::as_array) else { return views };
        for word in words.iter().filter_map(serde_json::Value::as_str) {
            if let Some(device) = FaceDevice::ALL.iter().find(|d| d.key() == word) {
                views.set_face(*device, false);
            }
        }
        views
    }
}

/// One device in a track's chain, the way `{` and `}` walk it: the
/// instrument, then each effect in signal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceRef {
    Instrument,
    Effect(usize),
}

impl crate::state::NavState {
    /// The devices on the cursor track, in signal order: its instrument,
    /// when it has one, then its effects. The MIDI rack's devices play
    /// notes rather than sound and keep to their own list.
    #[must_use]
    pub fn devices(&self) -> Vec<DeviceRef> {
        // A circle's chain, and a Dream layer's, have no instrument at
        // their head.
        let instrument = (self.panel().is_some() && !self.chain_borrowed()).then_some(DeviceRef::Instrument);
        let effects = self.fx_chain_here().len();
        instrument.into_iter().chain((0..effects).map(DeviceRef::Effect)).collect()
    }

    /// The device whose panel the right pane is showing.
    #[must_use]
    pub fn device_open(&self) -> Option<DeviceRef> {
        use crate::state::ClipTab;
        match self.clip_view.clip_tab {
            ClipTab::InstConfig => self.panel().is_some().then_some(DeviceRef::Instrument),
            ClipTab::Fx => self.clip_view.fx.slot.map(DeviceRef::Effect),
            _ => None,
        }
    }

    /// The device `steps` along the chain from the open one, if there is
    /// one there.
    #[must_use]
    pub fn device_beside(&self, steps: i32) -> Option<DeviceRef> {
        let list = self.devices();
        let at = list.iter().position(|d| Some(*d) == self.device_open())?;
        let to = at as i32 + steps;
        usize::try_from(to).ok().and_then(|i| list.get(i).copied())
    }

    /// The face device whose panel the clip view's right pane is showing —
    /// the instrument tab's instrument, or the open effect — face or not.
    #[must_use]
    pub fn face_device_here(&self) -> Option<FaceDevice> {
        use crate::state::ClipTab;
        match self.clip_view.clip_tab {
            ClipTab::InstConfig => FaceDevice::of_instrument(self.panel()?.instrument),
            ClipTab::Fx if self.clip_view.fx.midi_slot.is_none() => FaceDevice::of_effect(self.open_fx_type()?),
            _ => None,
        }
    }

    /// The face on screen, if the device there shows one.
    ///
    /// Never while source mode has the slot on loan: the borrowed
    /// instrument is shown as its panel, whose header says whose controls
    /// these are and that the pad gets them back, and whose keys are the
    /// ones the mode is taught by.
    #[must_use]
    pub fn face_here(&self) -> Option<FaceDevice> {
        self.face_device_here().filter(|d| self.device_views.shows_face(*d) && self.panel_source().is_none())
    }

    /// Whether the narrow `[synth]` column is the panel's index: while the
    /// `[inst]` tab beside it shows the controls, the column lists their
    /// sections instead of the same controls a second time.
    #[must_use]
    pub fn synth_column_is_index(&self) -> bool {
        use crate::state::{ClipTab, FxPanelTab};
        self.clip_view.fx_panel_tab == FxPanelTab::Synth
            && self.clip_view.clip_tab == ClipTab::InstConfig
            && self.panel_len() > 0
    }

    /// The instrument panel's sections, for the panel the cursor is on.
    #[must_use]
    pub fn panel_sections(&self) -> std::borrow::Cow<'static, [sections::Section]> {
        match self.panel() {
            Some(view) => sections::panel_sections(view.instrument, view.params.len()),
            None => std::borrow::Cow::Borrowed(&[]),
        }
    }

    /// Move the instrument panel's cursor to the first control of the
    /// section `delta` away, stopping at both ends: `[` and `]` on the
    /// panel, a page on the face, `j`/`k` on the narrow index.
    pub fn jump_section(&mut self, delta: i32) {
        let list = self.panel_sections();
        let Some(here) = sections::section_of(&list, self.clip_view.synth_param_cursor) else { return };
        let to = (here as i32 + delta).clamp(0, list.len() as i32 - 1) as usize;
        self.clip_view.synth_param_cursor = list[to].start;
        self.clip_view.on_bank = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every face device has its own bit and its own word, so one choice
    /// never sets another.
    #[test]
    fn every_device_is_its_own_choice() {
        let mut views = DeviceViews::default();
        for device in FaceDevice::ALL {
            assert!(views.shows_face(device), "{device:?} does not open on its face");
            assert!(!views.toggle(device));
            for other in FaceDevice::ALL.iter().filter(|d| **d != device) {
                assert!(views.shows_face(*other), "{device:?} switched {other:?} too");
            }
            assert!(views.toggle(device));
        }
        let words: Vec<&str> = FaceDevice::ALL.iter().map(|d| d.key()).collect();
        let mut unique = words.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), words.len());
    }

    /// The preference round-trips, and a word from somewhere else is passed
    /// over rather than refused.
    #[test]
    fn the_preference_round_trips() {
        let mut views = DeviceViews::default();
        views.set_face(FaceDevice::Eq, false);
        views.set_face(FaceDevice::Juno60, false);
        let pref = views.to_pref();
        assert_eq!(DeviceViews::from_pref(Some(&pref)), views);
        let odd = serde_json::json!(["eq", "theremin", 3]);
        let read = DeviceViews::from_pref(Some(&odd));
        assert!(!read.shows_face(FaceDevice::Eq));
        assert!(read.shows_face(FaceDevice::Juno60));
        assert_eq!(DeviceViews::from_pref(None), DeviceViews::default());
    }

    /// The devices with faces are the ones with sections and pictures to
    /// show on one.
    #[test]
    fn every_instrument_face_has_pages_and_pictures() {
        for &instrument in InstrumentType::ALL {
            if FaceDevice::of_instrument(instrument).is_some() {
                assert!(!sections::sections(instrument).is_empty(), "{} has a face and no pages", instrument.label());
                assert!(pictures::pictures(instrument, 0).is_some(), "{} has a face and no picture", instrument.label());
            }
        }
    }
}
