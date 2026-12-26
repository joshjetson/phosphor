//! The panel, read once a block into what the engine plays by: a pure
//! function of the 64 controls, so what a control does is in one place and
//! can be tested without playing a note.

use super::curves::{self, drawbar_gain, pedal_gains, PEDAL_CONTACTS};
use super::keys::contacts::BUSSES;
use super::keys::Routing;
use super::panel::*;
use super::percussion::{self, Tablets};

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
            click: p[P_CLICK],
            tune: p[P_TUNE],
            leakage: p[P_LEAKAGE],
            level: curves::db_to_gain(curves::level_db(p[P_LEVEL])) as f32,
        }
    }
}
