//! The organ's face, as pages: where each control is shown, and which page
//! `[` and `]` go to.
//!
//! Every other face pages through the instrument's sections. The organ's
//! sections split each drawbar set in two (a section is at most eight
//! controls, the Deck's eight knobs), but on the face a set is one picture
//! of nine bars, as on the console. So the face has its own pages: the
//! program and an overview of the whole console, then each drawbar set,
//! then every switch and knob together.

use phosphor_dsp::organ::{Set, P_PATCH, P_SUSTAIN, P_UPPER_SET};

/// A page of the organ's face.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrganPage {
    /// The program, and all five sets and the tablets at a glance.
    Patch,
    /// One drawbar set, as bars.
    Bars(Set),
    /// The tablets, the Leslie, the console and the keys.
    Switches,
}

impl OrganPage {
    /// Every page, in the order `]` walks them.
    pub const ALL: [Self; 7] = [
        Self::Patch,
        Self::Bars(Set::UpperB),
        Self::Bars(Set::UpperA),
        Self::Bars(Set::LowerB),
        Self::Bars(Set::LowerA),
        Self::Bars(Set::Pedal),
        Self::Switches,
    ];

    /// The page control `index` is shown on.
    #[must_use]
    pub fn of(index: usize) -> Self {
        if index == P_PATCH {
            Self::Patch
        } else {
            Set::of(index).map_or(Self::Switches, Self::Bars)
        }
    }

    /// Its place among the pages.
    #[must_use]
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Patch => "PATCH",
            Self::Bars(set) => set.name(),
            Self::Switches => "SWITCHES",
        }
    }

    /// The control a page opens on: the program, a set's 16', the first
    /// switch.
    #[must_use]
    pub fn first(self) -> usize {
        match self {
            Self::Patch => P_PATCH,
            Self::Bars(set) => set.first(),
            Self::Switches => P_UPPER_SET,
        }
    }

    /// The page `delta` along from this one, stopping at both ends.
    #[must_use]
    pub fn step(self, delta: i32) -> Self {
        let to = (self.index() as i32 + delta).clamp(0, Self::ALL.len() as i32 - 1);
        Self::ALL[to as usize]
    }
}

/// The controls on the SWITCHES page, in the order `j`/`k` walk them.
pub const SWITCHES: std::ops::RangeInclusive<usize> = P_UPPER_SET..=P_SUSTAIN;

impl crate::state::NavState {
    /// Whether the organ's face is on screen.
    #[must_use]
    pub fn organ_face_here(&self) -> bool {
        self.clip_view.clip_tab == crate::state::ClipTab::InstConfig && self.face_here() == Some(super::FaceDevice::B3)
    }

    /// Whether the organ's face is showing a drawbar page: where `j` and
    /// `k` pull a bar rather than walk the controls, and the mode tag says
    /// so.
    #[must_use]
    pub fn on_drawbars(&self) -> bool {
        self.organ_face_here() && matches!(OrganPage::of(self.clip_view.synth_param_cursor), OrganPage::Bars(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_dsp::organ::PARAM_COUNT;

    /// Every control is on exactly one page, each page opens on one of its
    /// own, and the pages come in console order.
    #[test]
    fn every_control_has_one_page() {
        for index in 0..PARAM_COUNT {
            let page = OrganPage::of(index);
            assert_eq!(OrganPage::of(page.first()), page, "{index}");
        }
        assert!(SWITCHES.clone().all(|i| OrganPage::of(i) == OrganPage::Switches));
        assert_eq!(OrganPage::Patch.step(-1), OrganPage::Patch);
        assert_eq!(OrganPage::Switches.step(1), OrganPage::Switches);
        assert_eq!(OrganPage::Patch.step(1), OrganPage::Bars(Set::UpperB));
        assert_eq!(*SWITCHES.end() + 1, PARAM_COUNT);
    }
}
