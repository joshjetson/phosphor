//! The wavetable synth's pages: its patch, each oscillator's three pages,
//! the sub and the noise, the two filters and how they are joined, the
//! envelopes, the LFOs and the macros, the matrix a slot a page, and how
//! it plays. Laid out from the synth's own blocks, so a page cannot drift
//! from the controls it holds; each page's layer is the row of
//! `pictures::WAVETABLE_LAYERS` its pictures draw, found there, so a page
//! cannot draw another block's picture either.

use phosphor_dsp::wavetable::panel::{
    env, env_param, filt, filter_param, lfo, lfo_param, macro_param, osc, osc_param, slot, slot_param, ENVS, FILTERS,
    LFOS, MACROS, OSCS, PARAM_COUNT, P_FILTER_MODE, P_NOISE_ON, P_POLY, P_SUB_ON, SLOTS,
};

use super::Picture::{AmpEnv, Filter, FilterEnv, Lfo, Table};
use super::{on, s, Picture, Section};
use crate::device::pictures::WAVETABLE_LAYERS;

pub(super) const WAVETABLE: &[Section] = &sections();

/// How many pages: the patch, three an oscillator, the sub, the noise, a
/// page a filter and one for how they are joined, a page an envelope and
/// an LFO, the macros, a slot a page, and how it plays.
const PAGES: usize = 1 + 3 * OSCS + 2 + FILTERS + 1 + ENVS + LFOS + 1 + SLOTS + 1;

/// Each oscillator's three page names.
const OSC_PAGES: [[&str; 3]; OSCS] = [["OSC A", "OSC A UNI", "OSC A OUT"], ["OSC B", "OSC B UNI", "OSC B OUT"]];
const FILTER_PAGES: [&str; FILTERS] = ["FILTER 1", "FILTER 2"];
const ENV_PAGES: [&str; ENVS] = ["ENV 1", "ENV 2", "ENV 3"];
const LFO_PAGES: [&str; LFOS] = ["LFO 1", "LFO 2", "LFO 3", "LFO 4"];
const MOD_PAGES: [&str; SLOTS] = [
    "MOD 1", "MOD 2", "MOD 3", "MOD 4", "MOD 5", "MOD 6", "MOD 7", "MOD 8", "MOD 9", "MOD 10", "MOD 11", "MOD 12",
    "MOD 13", "MOD 14", "MOD 15", "MOD 16", "MOD 17", "MOD 18", "MOD 19", "MOD 20", "MOD 21", "MOD 22", "MOD 23",
    "MOD 24", "MOD 25", "MOD 26", "MOD 27", "MOD 28", "MOD 29", "MOD 30", "MOD 31", "MOD 32",
];

/// Envelope `e`'s page: the first layer whose pictures draw it, and as
/// which envelope picture.
const fn env_page(e: usize) -> (usize, Picture) {
    let mut layer = 0;
    while layer < WAVETABLE_LAYERS.len() {
        let row = WAVETABLE_LAYERS[layer];
        if row.amp_env == e {
            return (layer, AmpEnv);
        }
        if row.filter_env == e {
            return (layer, FilterEnv);
        }
        layer += 1;
    }
    panic!("an envelope no layer draws")
}

/// The first layer whose pictures draw filter `n`'s response, or, with
/// `lfo`, LFO `n`'s wave.
const fn drawn_on(n: usize, lfo: bool) -> usize {
    let mut layer = 0;
    while layer < WAVETABLE_LAYERS.len() {
        let row = WAVETABLE_LAYERS[layer];
        if (if lfo { row.lfo } else { row.filter }) == n {
            return layer;
        }
        layer += 1;
    }
    panic!("a filter or LFO no layer draws")
}

const fn sections() -> [Section; PAGES] {
    let mut pages = [s("", 0, 0, None); PAGES];
    let mut n = 0;
    // Adds `section` as the next page.
    macro_rules! page {
        ($section:expr) => {{
            pages[n] = $section;
            n += 1;
        }};
    }
    page!(s("PATCH", 0, osc_param(0, osc::ON), None));
    // Each oscillator: what it plays, its stack, and where it goes.
    let bounds = [osc::ON, osc::BLEND, osc::OCT, osc::COUNT];
    let mut o = 0;
    while o < OSCS {
        let mut part = 0;
        while part < 3 {
            let (start, end) = (osc_param(o, bounds[part]), osc_param(o, bounds[part + 1]));
            page!(on(o, s(OSC_PAGES[o][part], start, end, Some(Table))));
            part += 1;
        }
        o += 1;
    }
    page!(s("SUB", P_SUB_ON, P_NOISE_ON, None));
    page!(s("NOISE", P_NOISE_ON, filter_param(0, 0), None));
    let mut f = 0;
    while f < FILTERS {
        let (start, end) = (filter_param(f, 0), filter_param(f, filt::COUNT));
        page!(on(drawn_on(f, false), s(FILTER_PAGES[f], start, end, Some(Filter))));
        f += 1;
    }
    page!(s("FILTERS", P_FILTER_MODE, env_param(0, 0), None));
    let mut e = 0;
    while e < ENVS {
        let (layer, picture) = env_page(e);
        page!(on(layer, s(ENV_PAGES[e], env_param(e, 0), env_param(e, env::COUNT), Some(picture))));
        e += 1;
    }
    let mut l = 0;
    while l < LFOS {
        page!(on(drawn_on(l, true), s(LFO_PAGES[l], lfo_param(l, 0), lfo_param(l, lfo::COUNT), Some(Lfo))));
        l += 1;
    }
    page!(s("MACROS", macro_param(0), macro_param(MACROS), None));
    let mut i = 0;
    while i < SLOTS {
        page!(s(MOD_PAGES[i], slot_param(i, 0), slot_param(i, slot::COUNT), None));
        i += 1;
    }
    page!(s("VOICE", P_POLY, PARAM_COUNT, None));
    assert!(n == PAGES, "the wavetable synth's page count is off");
    pages
}
