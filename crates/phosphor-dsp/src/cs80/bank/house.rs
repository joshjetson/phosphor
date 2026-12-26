//! Bank B: Phosphor's own CS-80 voicings, each two factory channels from
//! the chart with the levers the chart leaves alone put to work — the
//! touch, the ribbon, the sub oscillator, the ring modulator, the chorus.
//!
//! Named for what they sound like, never after a record, a film or a
//! player.

use crate::switch::knob_for;

use super::super::panel::*;
use super::chart::*;
use super::{lever, row, Named};

/// One voicing: the chart rows for Channel I and II, then what changes,
/// as `(parameter, knob)`.
struct Voicing {
    first: usize,
    second: usize,
    edits: &'static [(usize, f32)],
    named: Named,
}

/// An edit's target past every parameter: the lever at `offset` on both
/// channels at once.
const BOTH: usize = PARAM_COUNT;

const fn both(offset: usize) -> usize {
    BOTH + offset
}

const fn v(first: usize, second: usize, edits: &'static [(usize, f32)], name: &'static str, label: &'static str) -> Voicing {
    Voicing { first, second, edits, named: Named { name, label } }
}

const CHORUS: f32 = knob_for(1, 3);
const TREMOLO: f32 = knob_for(2, 3);
const FEET_16: f32 = knob_for(0, 6);
const FEET_4: f32 = knob_for(3, 6);

pub(super) const COUNT: usize = 16;

const HOUSE: [Voicing; COUNT] = [
    v(BRASS_1, BRASS_2, &[
        (both(C_AFTER_BR), lever(8.0)), (ch(0, C_F_ATTACK), lever(9.0)), (P_INITIAL_BEND, lever(3.0)),
        (P_CHORUS, CHORUS), (P_SUB_VCO, lever(1.5)), (P_AFTER_VCO, lever(5.0)),
    ], "Swell Brass", "B01 SwellBrs"),
    v(BRASS_1, BRASS_1, &[
        (both(C_AFTER_BR), lever(10.0)), (P_DETUNE, 0.6), (ch(1, C_F_ATTACK), lever(6.0)),
        (P_CHORUS, CHORUS), (P_CHORUS_DEPTH, lever(7.0)),
    ], "Neon Brass", "B02 NeonBrs"),
    v(STRING_1, STRING_2, &[
        (both(C_ATTACK), lever(7.0)), (both(C_RELEASE), lever(7.0)), (P_DETUNE, 0.58),
        (P_CHORUS, CHORUS), (P_CHORUS_DEPTH, lever(7.0)),
    ], "Rain Strings", "B03 RainStrs"),
    v(STRING_3, STRING_4, &[
        (both(C_AFTER_LV), lever(10.0)), (both(C_AFTER_BR), lever(6.0)), (both(C_ATTACK), lever(6.5)),
        (P_CHORUS, CHORUS),
    ], "Touch Pad", "B04 TouchPad"),
    v(FLUTE, BRASS_3, &[
        (P_MIX, 0.6), (P_PORTA, 0.3), (P_SUB_VCO, lever(1.0)), (P_SUB_SPEED, 0.55), (P_AFTER_VCO, lever(7.0)),
        (ch(1, C_AFTER_BR), lever(7.0)), (P_CHORUS, CHORUS),
    ], "Ribbon Lead", "B05 RibbnLd"),
    v(BASS, BASS, &[
        (ch(0, C_FEET), FEET_16), (P_DETUNE, 0.55), (P_PORTA, 0.25),
        (ch(1, C_LPF), lever(3.0)),
    ], "Glide Bass", "B06 GlideBas"),
    // The harpsichord side is given a longer decay and a little sustain, so
    // the bell rings on under the strike rather than dying with it, and its
    // high-pass opened down so the bell has a body; the ring is mixed in at
    // about a third, so the struck tone stays in the sound.
    v(E_PIANO, HARPSI_2, &[
        (P_RING_MOD, lever(3.5)), (P_RING_SPEED, 0.72), (P_RING_DEPTH, lever(3.0)),
        (P_RING_ATTACK, lever(2.0)), (P_RING_DECAY, lever(6.0)), (P_CHORUS, CHORUS),
        (ch(1, C_DECAY), lever(7.5)), (ch(1, C_SUSTAIN), lever(3.0)), (ch(1, C_HPF), lever(3.0)),
    ], "Ring Bells", "B07 RingBell"),
    v(E_PIANO, E_PIANO, &[
        (P_DETUNE, 0.56), (P_CHORUS, TREMOLO), (P_CHORUS_SPEED, lever(5.0)), (P_CHORUS_DEPTH, lever(6.0)),
    ], "Tremolo Keys", "B08 TremKeys"),
    v(HARPSI_1, ORGAN_1, &[
        (ch(1, C_FEET), FEET_4), (P_MIX, 0.4), (P_CHORUS, CHORUS), (P_CHORUS_DEPTH, lever(6.0)),
    ], "Glass Harp", "B09 GlassHrp"),
    v(STRING_4, BRASS_2, &[
        (both(C_F_ATTACK), lever(10.0)), (both(C_F_DECAY), lever(9.0)), (both(C_IL), lever(10.0)),
        (P_CHORUS, CHORUS), (P_CHORUS_DEPTH, lever(6.0)),
    ], "Slow Sweep", "B10 SlowSwp"),
    v(FLUTE, ORGAN_2, &[
        (P_SUB_VCO, lever(1.5)), (P_SUB_SPEED, 0.52), (P_MIX, 0.4),
        (P_CHORUS, CHORUS),
    ], "Hollow Flute", "B11 HollowFl"),
    v(CLAV_1, CLAV_2, &[
        (both(C_AFTER_BR), lever(9.0)), (both(C_RES_L), lever(8.0)), (P_DETUNE, 0.55),
    ], "Wah Clav", "B12 WahClav"),
    v(ORGAN_1, BASS, &[
        (ch(0, C_FEET), FEET_16), (ch(1, C_FEET), FEET_16), (P_SUB_VCF, lever(3.0)), (P_SUB_SPEED, 0.2),
        (P_SUSTAIN, lever(6.0)), (P_CHORUS, CHORUS),
    ], "Sub Drone", "B13 SubDrone"),
    v(STRING_2, FLUTE, &[
        (P_DETUNE, 0.6), (P_CHORUS, CHORUS), (P_CHORUS_DEPTH, lever(8.0)), (P_CHORUS_SPEED, lever(3.0)),
        (ch(1, C_ATTACK), lever(6.0)),
    ], "Chorus Choir", "B14 Choir"),
    v(BRASS_3, GUITAR_2, &[
        (ch(0, C_LPF), lever(6.0)), (ch(1, C_LPF), lever(5.0)), (P_DETUNE, 0.56), (P_CHORUS, CHORUS),
    ], "Bright Poly", "B15 BrightPl"),
    v(BRASS_1, STRING_4, &[
        (ch(0, C_LPF), lever(2.5)), (ch(0, C_RES_L), lever(6.0)), (ch(1, C_LPF), lever(4.0)), (P_DETUNE, 0.56),
        (P_CHORUS, CHORUS),
    ], "Dark Poly", "B16 DarkPoly"),
];

/// Voicing `index`'s whole panel, as patch number `patch`.
pub(super) const fn panel_of(index: usize, patch: usize) -> [f32; PARAM_COUNT] {
    let voicing = &HOUSE[index];
    let mut p = super::panel(patch, row(voicing.first), row(voicing.second));
    let mut i = 0;
    while i < voicing.edits.len() {
        let (at, value) = voicing.edits[i];
        if at >= BOTH {
            p[ch(0, at - BOTH)] = value;
            p[ch(1, at - BOTH)] = value;
        } else {
            p[at] = value;
        }
        i += 1;
    }
    p
}

const fn names() -> [Named; COUNT] {
    let mut out = [const { Named { name: "", label: "" } }; COUNT];
    let mut i = 0;
    while i < COUNT {
        out[i] = Named { name: HOUSE[i].named.name, label: HOUSE[i].named.label };
        i += 1;
    }
    out
}

/// Each voicing's name and label, in bank order.
pub(super) const NAMES: [Named; COUNT] = names();
