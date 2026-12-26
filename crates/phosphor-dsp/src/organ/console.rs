//! The panel, read once a block into what the engine plays by: a pure
//! function of the 64 controls, so what a control does is in one place and
//! can be tested without playing a note.

use crate::level::db_to_gain;
use crate::switch::selector;

use super::curves::{self, drawbar_gain, pedal_gains, PEDAL_CONTACTS};
use super::keys::contacts::BUSSES;
use super::keys::Routing;
use super::leslie::{self, Speed};
use super::panel::*;
use super::percussion::{self, Tablets};
use super::scanner::Setting;

/// Everything a block plays by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Console {
    pub routing: Routing,
    /// Each manual's busbar gains, the drawbars of the set its adjust key
    /// has chosen; the pedals' contacts'.
    pub upper: [f32; BUSSES],
    pub lower: [f32; BUSSES],
    pub pedal: [f32; PEDAL_CONTACTS],
    /// The percussion's tablets, when it is on (upper manual on its B set
    /// only), and its source busbar's gains.
    pub percussion: Option<Tablets>,
    pub percussion_source: [f32; BUSSES],
    /// The vibrato knob, and which manuals its tablets send through it:
    /// the lower tablet carries the pedals too (V).
    pub vibrato: Setting,
    pub vibrato_upper: bool,
    pub vibrato_lower: bool,
    /// The EXPR knob (the pedal at rest), the VOLUME tablet's soft
    /// position, and the drive's gain into its curve (`None`: out).
    pub expression: f32,
    pub soft: bool,
    pub drive: Option<f64>,
    /// The Leslie's controls, its speed as the switch has it; and whether
    /// the sustain pedal is its speed switch.
    pub leslie: leslie::Settings,
    pub sustain_leslie: bool,
    pub click: f32,
    pub tune: f32,
    pub leakage: f32,
    /// The level knob's gain.
    pub level: f32,
}

/// The gains of the drawbar set at `first`.
fn bars(params: &[f32; PARAM_COUNT], first: usize) -> [f32; BUSSES] {
    std::array::from_fn(|bar| drawbar_gain(drawbar_position(params[first + bar])) as f32)
}

impl Console {
    pub(crate) fn read(p: &[f32; PARAM_COUNT]) -> Self {
        let upper_on_b = is_on(p[P_UPPER_SET]);
        let mut upper = bars(p, if upper_on_b { P_UPPER_B } else { P_UPPER_A });
        let lower = bars(p, if is_on(p[P_LOWER_SET]) { P_LOWER_B } else { P_LOWER_A });
        let percussion =
            (is_on(p[P_PERC]) && upper_on_b).then(|| Tablets { soft: is_on(p[P_PERC_SOFT]), fast: is_on(p[P_PERC_FAST]) });
        let mut percussion_source = [0.0; BUSSES];
        if let Some(tablets) = percussion {
            // The 1' busbar is the percussion's key sensor, not a drawbar's,
            // and at normal volume the whole manual drops to balance it.
            upper[percussion::SENSOR_BUS] = 0.0;
            if !tablets.soft {
                upper = upper.map(|gain| gain * percussion::NORMAL_MANUAL);
            }
            let source = if is_on(p[P_PERC_THIRD]) { percussion::THIRD_BUS } else { percussion::SECOND_BUS };
            percussion_source[source] = percussion::SOURCE_TAP;
        }
        Self {
            routing: Routing { mode: keys_mode(p[P_KEYS]), split: split_note(p[P_SPLIT]), pedal_split: split_note(p[P_PEDAL_SPLIT]) },
            upper,
            lower,
            pedal: pedal_gains(drawbar_position(p[P_PEDAL_16]), drawbar_position(p[P_PEDAL_8])),
            percussion,
            percussion_source,
            vibrato: Setting::from_position(selector(p[P_VIBRATO], VIBRATOS.len())),
            vibrato_upper: is_on(p[P_VIB_UPPER]),
            vibrato_lower: is_on(p[P_VIB_LOWER]),
            expression: p[P_EXPRESSION],
            soft: is_on(p[P_VOLUME]),
            drive: curves::drive_db(p[P_DRIVE]).map(db_to_gain),
            leslie: leslie::Settings {
                speed: Speed::from_position(selector(p[P_LESLIE], LESLIE.len())),
                bypass: is_on(p[P_ROTOR]),
                horn_db: curves::horn_db(p[P_HORN_LEVEL]),
                ramp: curves::ramp_scale(p[P_RAMP]),
                spread: curves::spread_degrees(p[P_SPREAD]).to_radians(),
            },
            sustain_leslie: is_on(p[P_SUSTAIN]),
            click: p[P_CLICK],
            tune: p[P_TUNE],
            leakage: p[P_LEAKAGE],
            level: db_to_gain(curves::level_db(p[P_LEVEL])) as f32,
        }
    }
}
