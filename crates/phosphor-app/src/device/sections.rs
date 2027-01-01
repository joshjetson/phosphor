//! An instrument's controls in the groups its front panel draws them in:
//! OSC, FILTER, ENV and the rest.
//!
//! One list serves three readers. The instrument panel boxes each group,
//! the device face shows one group as a page of knobs, and the Deck's eight
//! column knobs turn the same page — so the knob a player reaches for on the
//! screen is the knob under their hand on the desk.
//!
//! A section is a run of neighbouring controls. Every instrument already
//! lists its controls in front-panel order, so grouping never reorders them:
//! the cursor walks a section and on into the next exactly as it walked the
//! flat list, and nothing saved against a control's index moves. No section
//! holds more than eight, which is a page of knobs.

use crate::state::InstrumentType;

mod wavetable;
use wavetable::WAVETABLE;

/// Which picture a section's controls change: what lights on the panel's
/// picture strip while the cursor is in it, and what a face draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picture {
    /// The envelope that sweeps the filter.
    FilterEnv,
    /// The amplifier's envelope.
    AmpEnv,
    /// The filter's response.
    Filter,
    /// The LFO's wave.
    Lfo,
    /// The oscillator's wavetable: the wavetable synth's oscillator pages.
    Table,
    /// The wave oscillator `n` (counted from 0) makes, drawn from the
    /// oscillator itself: an oscillator page. On a Juno its one page is
    /// the whole DCO and its mixer.
    Osc(u8),
}

/// One group: its name, the controls `start..end`, its picture, and which
/// of the instrument's layers it belongs to — 0 for every instrument but
/// those with two of something: the CS-80, whose Channel II pages are
/// layer 1 and draw Channel II's pictures, and the wavetable synth, whose
/// oscillator B and filter 2 pages are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub name: &'static str,
    pub start: usize,
    pub end: usize,
    pub picture: Option<Picture>,
    pub layer: usize,
}

impl Section {
    #[must_use]
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    #[must_use]
    pub fn contains(&self, index: usize) -> bool {
        (self.start..self.end).contains(&index)
    }
}

/// The most controls a section holds: a page of the face, a page of the Deck.
pub const PAGE: usize = 8;

const fn s(name: &'static str, start: usize, end: usize, picture: Option<Picture>) -> Section {
    Section { name, start, end, picture, layer: 0 }
}

/// A section of layer `layer`.
const fn on(layer: usize, section: Section) -> Section {
    Section { layer, ..section }
}

use Picture::{AmpEnv, Filter, FilterEnv, Lfo, Osc};

const SYNTH: &[Section] = &[
    s("PATCH", 0, 1, None),
    s("OSC A", 1, 7, Some(Osc(0))),
    s("OSC B", 7, 13, Some(Osc(1))),
    s("OSC C", 13, 19, Some(Osc(2))),
    s("OSC D", 19, 26, Some(Osc(3))),
    s("MIX", 26, 30, None),
    s("FILTER", 30, 35, Some(Filter)),
    s("AMP", 35, 37, Some(AmpEnv)),
    s("LFO", 37, 41, Some(Lfo)),
    s("ENV 1", 41, 45, Some(AmpEnv)),
    s("ENV 2", 45, 49, Some(FilterEnv)),
    s("MOD 1-2", 49, 55, None),
    s("MOD 3-4", 55, 61, None),
    s("MOD 5-6", 61, 67, None),
];

const JUNO: &[Section] = &[
    s("PATCH", 0, 1, None),
    s("LFO", 1, 3, Some(Lfo)),
    s("DCO", 3, 11, Some(Osc(0))),
    s("FILTER", 11, 18, Some(Filter)),
    s("AMP", 18, 20, Some(AmpEnv)),
    s("ENV", 20, 24, Some(FilterEnv)),
    s("CHORUS", 24, 25, None),
];

/// The 106's front panel, then the controls to the left of its keys: the
/// assign buttons, portamento and the bender's three sliders.
const JUNO106: &[Section] = &[
    s("PATCH", 0, 1, None),
    s("LFO", 1, 3, Some(Lfo)),
    s("DCO", 3, 11, Some(Osc(0))),
    s("FILTER", 11, 18, Some(Filter)),
    s("AMP", 18, 20, Some(AmpEnv)),
    s("ENV", 20, 24, Some(FilterEnv)),
    s("CHORUS", 24, 25, None),
    s("PERFORM", 25, 31, None),
];

const JUPITER: &[Section] = &[
    s("PATCH", 0, 3, None),
    s("LFO", 3, 6, Some(Lfo)),
    s("VCO", 6, 11, Some(Osc(0))),
    s("VCO 2", 11, 15, Some(Osc(1))),
    s("FILTER", 15, 23, Some(Filter)),
    s("VCA", 23, 24, Some(AmpEnv)),
    s("ENV 1", 24, 28, Some(FilterEnv)),
    s("ENV 2", 28, 32, Some(AmpEnv)),
];

const ODYSSEY: &[Section] = &[
    s("PATCH", 0, 4, None),
    s("VCO 1", 4, 9, Some(Osc(0))),
    s("VCO 1 MOD", 9, 14, Some(Osc(0))),
    s("VCO 2", 14, 19, Some(Osc(1))),
    s("VCO 2 MOD", 19, 24, Some(Osc(1))),
    s("LFO S/H", 24, 31, Some(Lfo)),
    s("MIXER", 31, 37, None),
    s("FILTER", 37, 43, Some(Filter)),
    s("FLT MOD", 43, 47, Some(Filter)),
    s("AMP", 47, 50, Some(AmpEnv)),
    s("ENV", 50, 56, Some(FilterEnv)),
    s("ENV TRIG", 56, 59, None),
];

const PHATTY: &[Section] = &[
    s("PLAY", 0, 6, None),
    s("MOD", 6, 13, Some(Lfo)),
    s("OSC 1", 13, 18, Some(Osc(0))),
    s("OSC 2", 18, 22, Some(Osc(1))),
    s("FILTER", 22, 29, Some(Filter)),
    s("FLT ENV", 29, 33, Some(FilterEnv)),
    s("VOL ENV", 33, 37, Some(AmpEnv)),
    s("VOICE", 37, 41, None),
];

const PROPHET6: &[Section] = &[
    s("PROGRAM", 0, 2, None),
    s("OSC 1", 2, 6, Some(Osc(0))),
    s("OSC 2", 6, 13, Some(Osc(1))),
    s("MIXER", 13, 17, None),
    s("HP FILTER", 17, 22, Some(Filter)),
    s("LP FILTER", 22, 27, Some(Filter)),
    s("FLT ENV", 27, 31, Some(FilterEnv)),
    s("AMP", 31, 37, Some(AmpEnv)),
    s("LFO", 37, 42, Some(Lfo)),
    s("LFO DEST", 42, 46, Some(Lfo)),
    s("POLY MOD", 46, 53, None),
    s("AFTERTCH", 53, 60, None),
    s("FX A", 60, 68, None),
    s("FX B", 68, 75, None),
    s("VOICE", 75, 81, None),
    s("OUTPUT", 81, 84, None),
];

const TEO5: &[Section] = &[
    s("PROGRAM", 0, 2, None),
    s("OSC 1", 2, 8, Some(Osc(0))),
    s("OSC 1 B", 8, 12, Some(Osc(0))),
    s("OSC 2", 12, 18, Some(Osc(1))),
    s("OSC 2 B", 18, 23, Some(Osc(1))),
    s("MIX", 23, 30, None),
    s("FILTER", 30, 35, Some(Filter)),
    s("ENV 1", 35, 42, Some(FilterEnv)),
    s("ENV 2", 42, 49, Some(AmpEnv)),
    s("ENV ROUTE", 49, 52, None),
    s("LFO 1", 52, 60, Some(Lfo)),
    s("LFO 2", 60, 68, None),
    s("M1-2", 68, 74, None),
    s("M3-4", 74, 80, None),
    s("M5-6", 80, 86, None),
    s("M7-8", 86, 92, None),
    s("M9-10", 92, 98, None),
    s("M11-12", 98, 104, None),
    s("M13-14", 104, 110, None),
    s("M15-16", 110, 116, None),
    s("FX", 116, 123, None),
    s("REVERB", 123, 129, None),
    s("OUTPUT", 129, 133, None),
    s("VOICE", 133, 140, None),
    s("KEYS", 140, 147, None),
];

const DX7: &[Section] = &[s("VOICE", 0, 8, Some(AmpEnv)), s("BANK", 8, 9, None)];

const RHODES: &[Section] = &[
    s("PATCH", 0, 1, None),
    s("TONE", 1, 8, None),
    s("PICKUP", 8, 12, None),
    s("VIB OUT", 12, 15, None),
];

/// The B3's console. Each drawbar set is two pages, split after the 4':
/// the foundation, 16' to 4', then the upper harmonics, 2⅔' to 1'.
const B3: &[Section] = &[
    s("PATCH", 0, 1, None),
    s("UB LOW", 1, 5, None),
    s("UB HIGH", 5, 10, None),
    s("UA LOW", 10, 14, None),
    s("UA HIGH", 14, 19, None),
    s("LB LOW", 19, 23, None),
    s("LB HIGH", 23, 28, None),
    s("LA LOW", 28, 32, None),
    s("LA HIGH", 32, 37, None),
    s("PEDAL", 37, 39, None),
    s("SET+PERC", 39, 45, None),
    s("VIBRATO", 45, 48, None),
    s("LESLIE", 48, 53, None),
    s("CONSOLE", 53, 59, None),
    s("KEYS", 59, 64, None),
];

/// One CS-80 channel's five pages, `names` its page names, starting at the
/// channel's first lever: the VCO, the two filters, the VCF envelope, the
/// VCA and its envelope, the touch levers.
const fn cs80_channel(channel: usize, names: [&'static str; 5]) -> [Section; 5] {
    use phosphor_dsp::cs80::{ch, C_FEET, C_HPF, C_IL, C_INITIAL_BR, C_VCF_LEVEL, CH_STRIDE};
    [
        on(channel, s(names[0], ch(channel, C_FEET), ch(channel, C_HPF), None)),
        on(channel, s(names[1], ch(channel, C_HPF), ch(channel, C_IL), Some(Filter))),
        on(channel, s(names[2], ch(channel, C_IL), ch(channel, C_VCF_LEVEL), Some(FilterEnv))),
        on(channel, s(names[3], ch(channel, C_VCF_LEVEL), ch(channel, C_INITIAL_BR), Some(AmpEnv))),
        on(channel, s(names[4], ch(channel, C_INITIAL_BR), ch(channel, CH_STRIDE), None)),
    ]
}

const CS80_I: [Section; 5] = cs80_channel(0, ["I VCO", "I VCF", "I F.ENV", "I VCA", "I TOUCH"]);
const CS80_II: [Section; 5] = cs80_channel(1, ["II VCO", "II VCF", "II F.ENV", "II VCA", "II TOUCH"]);

/// The CS-80's global levers, then Channel I's five pages and Channel II's.
const CS80: &[Section] = {
    use phosphor_dsp::cs80::{GLOBAL_COUNT, P_CHORUS, P_INITIAL_BEND, P_PORTA, P_RING_MOD, P_SCALE_BR_LOW, P_SUB_FUNCTION};
    &[
        s("PATCH", 0, P_PORTA, None),
        s("PLAY", P_PORTA, P_SUB_FUNCTION, None),
        s("SUB OSC", P_SUB_FUNCTION, P_INITIAL_BEND, Some(Lfo)),
        s("TOUCH", P_INITIAL_BEND, P_SCALE_BR_LOW, None),
        s("KEY SCALE", P_SCALE_BR_LOW, P_RING_MOD, None),
        s("RING", P_RING_MOD, P_CHORUS, None),
        s("CHORUS", P_CHORUS, GLOBAL_COUNT, None),
        CS80_I[0], CS80_I[1], CS80_I[2], CS80_I[3], CS80_I[4],
        CS80_II[0], CS80_II[1], CS80_II[2], CS80_II[3], CS80_II[4],
    ]
};

/// The sections of `instrument`'s panel, in panel order. Empty for the
/// instruments whose panel is not a front panel — a drum kit's strips, a
/// sampler's two globals, a plugin's list — which draw as one plain group.
#[must_use]
pub fn sections(instrument: InstrumentType) -> &'static [Section] {
    match instrument {
        InstrumentType::Synth => SYNTH,
        InstrumentType::Juno60 => JUNO,
        InstrumentType::Juno106 => JUNO106,
        InstrumentType::Jupiter8 => JUPITER,
        InstrumentType::Odyssey => ODYSSEY,
        InstrumentType::LittlePhatty => PHATTY,
        InstrumentType::Prophet6 => PROPHET6,
        InstrumentType::Teo5 => TEO5,
        InstrumentType::DX7 => DX7,
        InstrumentType::Rhodes => RHODES,
        InstrumentType::B3 => B3,
        InstrumentType::Cs80 => CS80,
        InstrumentType::Wavetable => WAVETABLE,
        InstrumentType::DrumRack
        | InstrumentType::Sampler
        | InstrumentType::Sequencer
        | InstrumentType::External
        | InstrumentType::Dream
        | InstrumentType::Plugin(_) => &[],
    }
}

/// The sections a panel of `count` controls is drawn in: the instrument's
/// own, or — for one whose panel is a plain list — pages of eight with no
/// names, so every panel groups, pages and jumps the same way. Borrowed for
/// every built-in front panel; only a plain list builds its pages.
#[must_use]
pub fn panel_sections(instrument: InstrumentType, count: usize) -> std::borrow::Cow<'static, [Section]> {
    let own = sections(instrument);
    if !own.is_empty() {
        return std::borrow::Cow::Borrowed(own);
    }
    std::borrow::Cow::Owned(
        (0..count).step_by(PAGE).map(|start| s("", start, (start + PAGE).min(count), None)).collect(),
    )
}

/// Which of `sections` holds control `index`: a binary search, since they
/// run end to end. `None` past the end, or with no sections.
#[must_use]
pub fn section_of(sections: &[Section], index: usize) -> Option<usize> {
    let at = sections.partition_point(|s| s.end <= index);
    sections.get(at).filter(|s| s.contains(index)).map(|_| at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every instrument's sections run end to end over every control, none
    /// empty and none past a page — so no control is lost from the panel,
    /// none is in two places, and each fits a page of the face.
    #[test]
    fn the_sections_cover_every_control_once() {
        for &instrument in InstrumentType::ALL {
            let list = sections(instrument);
            if list.is_empty() {
                continue;
            }
            let count = crate::param_names::param_names(instrument).len();
            let mut next = 0;
            for section in list {
                assert_eq!(section.start, next, "{} {} starts in the wrong place", instrument.label(), section.name);
                assert!(!section.is_empty(), "{} {} is empty", instrument.label(), section.name);
                assert!(section.len() <= PAGE, "{} {} is more than a page", instrument.label(), section.name);
                assert!(section.name.len() <= 10, "{} {} is too long a name", instrument.label(), section.name);
                next = section.end;
            }
            assert_eq!(next, count, "{} has controls past its last section", instrument.label());
        }
    }

    /// The search lands each control in its own section.
    #[test]
    fn a_control_finds_its_section() {
        let list = sections(InstrumentType::Juno60);
        assert_eq!(section_of(list, 0), Some(0));
        assert_eq!(section_of(list, phosphor_dsp::juno::P_RESO).map(|i| list[i].name), Some("FILTER"));
        assert_eq!(section_of(list, phosphor_dsp::juno::P_CHORUS).map(|i| list[i].name), Some("CHORUS"));
        assert_eq!(section_of(list, phosphor_dsp::juno::PARAM_COUNT), None);
        assert_eq!(section_of(&[], 0), None);
    }

    /// The names the sections were written against: a control added in
    /// the middle of an instrument moves its neighbours, and this is where
    /// that shows.
    #[test]
    fn the_sections_begin_where_their_controls_do() {
        let first = |instrument: InstrumentType, name: &str| {
            let names = crate::param_names::param_names(instrument);
            let section = sections(instrument).iter().find(|s| s.name == name).unwrap();
            names.get(section.start).unwrap().to_string()
        };
        assert_eq!(first(InstrumentType::Synth, "FILTER"), "drive");
        assert_eq!(first(InstrumentType::Synth, "ENV 2"), "attack 2");
        assert_eq!(first(InstrumentType::Juno60, "FILTER"), "hpf");
        assert_eq!(first(InstrumentType::Juno60, "ENV"), "attack");
        assert_eq!(first(InstrumentType::Jupiter8, "FILTER"), "hpf");
        assert_eq!(first(InstrumentType::Jupiter8, "ENV 1"), "env1 a");
        assert_eq!(first(InstrumentType::Odyssey, "FILTER"), "hpf");
        assert_eq!(first(InstrumentType::Odyssey, "ENV"), "ar a");
        assert_eq!(first(InstrumentType::LittlePhatty, "FILTER"), "cutoff");
        assert_eq!(first(InstrumentType::LittlePhatty, "VOL ENV"), "vol atk");
        assert_eq!(first(InstrumentType::Prophet6, "LP FILTER"), "lp freq");
        assert_eq!(first(InstrumentType::Prophet6, "FX A"), "distort");
        assert_eq!(first(InstrumentType::Teo5, "FILTER"), "cutoff");
        assert_eq!(first(InstrumentType::Teo5, "M15-16"), "m15 src");
        assert_eq!(first(InstrumentType::Teo5, "KEYS"), "split -1");
        assert_eq!(first(InstrumentType::DX7, "BANK"), "bank");
        assert_eq!(first(InstrumentType::Rhodes, "PICKUP"), "voicing");
        assert_eq!(first(InstrumentType::Cs80, "SUB OSC"), "function");
        assert_eq!(first(InstrumentType::Cs80, "I VCF"), "I hpf");
        assert_eq!(first(InstrumentType::Cs80, "II F.ENV"), "II il");
        assert_eq!(first(InstrumentType::Cs80, "II TOUCH"), "II i.br");
    }

    /// Every oscillator page is one its instrument plays a picture for, at
    /// its default sound: a wave with some height, named in words.
    #[test]
    fn every_oscillator_page_draws_a_wave() {
        use crate::device::pictures::{pictures, Pictures};
        let mut pages = 0;
        for &instrument in InstrumentType::ALL {
            for section in sections(instrument) {
                let Some(Picture::Osc(n)) = section.picture else { continue };
                let Some(Pictures::Subtractive(set)) = pictures(instrument, section.layer) else {
                    panic!("{} has an oscillator page and no pictures", instrument.label());
                };
                let osc = set.osc.unwrap_or_else(|| panic!("{} {} draws no oscillator", instrument.label(), section.name));
                let picture = osc(&crate::preset::defaults(instrument), usize::from(n));
                let tall = (0..200).map(|i| picture.level(f64::from(i) / 199.0)).fold(0.0f64, |m, v| m.max(v.abs()));
                assert!(tall > 0.5 || !picture.heard, "{} {} draws a flat line", instrument.label(), section.name);
                assert!(!picture.words.is_empty(), "{} {} has no words", instrument.label(), section.name);
                pages += 1;
            }
        }
        assert_eq!(pages, 20, "the eight instruments' oscillator pages");
    }

    /// The CS-80's Channel II pages are its second layer, so they draw
    /// Channel II's pictures. Each of the wavetable synth's pages is the
    /// layer whose pictures draw its own block — oscillator B's table,
    /// filter 2's response, ENV 3's shape, LFO 4's wave. Every other
    /// instrument's page is the first.
    #[test]
    fn each_page_draws_its_own_layer() {
        use crate::device::pictures::wavetable_layer;
        for section in sections(InstrumentType::Cs80) {
            assert_eq!(section.layer, usize::from(section.name.starts_with("II ")), "{}", section.name);
        }
        for section in sections(InstrumentType::Wavetable) {
            let row = wavetable_layer(section.layer);
            let number = |prefix: &str| section.name.strip_prefix(prefix).and_then(|n| n.parse::<usize>().ok()).map(|n| n - 1);
            let drawn = match section.picture {
                Some(Picture::Table) => section.layer == usize::from(section.name.starts_with("OSC B")),
                Some(Filter) => number("FILTER ") == Some(row.filter),
                Some(AmpEnv) => number("ENV ") == Some(row.amp_env),
                Some(FilterEnv) => number("ENV ") == Some(row.filter_env),
                Some(Lfo) => number("LFO ") == Some(row.lfo),
                // Its oscillators draw their tables, never a plain wave.
                Some(Osc(_)) => false,
                None => section.layer == 0,
            };
            assert!(drawn, "{} is on layer {}, which draws another block", section.name, section.layer);
        }
        let layered = [InstrumentType::Cs80, InstrumentType::Wavetable];
        assert!(InstrumentType::ALL.iter().filter(|i| !layered.contains(i)).all(|&i| sections(i).iter().all(|s| s.layer == 0)));
    }
}
