//! A strip's channel EQ as a song file keeps it.
//!
//! Written only when it is not where a new strip's is — every knob at its
//! centre, the mid at 1 kHz, the cut off and EQ IN in — so a song nobody
//! turned an EQ on is byte for byte the file it was before the EQ existed,
//! and a file from then opens flat. Each field is absent at its own
//! default, so a song that only cut the lows says only that.

use phosphor_dsp::fx::channel_eq::{EqSettings, MID_DEFAULT_HZ};
use serde::{Deserialize, Serialize};

use super::{is_false, is_true, is_zero, yes};

/// The EQ in a file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SessionEq {
    /// EQ IN, written only when it is out.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub on: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub low_cut: bool,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub low_db: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mid_db: f32,
    #[serde(default = "mid_hz", skip_serializing_if = "is_mid_hz")]
    pub mid_hz: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub high_db: f32,
}

fn mid_hz() -> f32 {
    MID_DEFAULT_HZ
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's `skip_serializing_if` shape
fn is_mid_hz(v: &f32) -> bool {
    *v == MID_DEFAULT_HZ
}

/// What a strip's EQ writes: nothing at all when it is a new strip's.
#[must_use]
pub fn to_session(eq: EqSettings) -> Option<SessionEq> {
    (eq != EqSettings::FLAT).then_some(SessionEq {
        on: eq.on,
        low_cut: eq.low_cut,
        low_db: eq.low_db,
        mid_db: eq.mid_db,
        mid_hz: eq.mid_hz,
        high_db: eq.high_db,
    })
}

/// What a strip's EQ reads: flat when the file has none, and every number
/// back inside its travel whatever the file says.
#[must_use]
pub fn from_session(saved: Option<&SessionEq>) -> EqSettings {
    saved.map_or(EqSettings::FLAT, |s| {
        EqSettings { on: s.on, low_cut: s.low_cut, low_db: s.low_db, mid_db: s.mid_db, mid_hz: s.mid_hz, high_db: s.high_db }
            .clamped()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat EQ writes nothing; a turned one comes back as it went, its
    /// untouched fields left out of the file.
    #[test]
    fn flat_writes_nothing_and_a_turned_eq_round_trips() {
        assert_eq!(to_session(EqSettings::FLAT), None);
        let turned = EqSettings { low_cut: true, mid_db: -4.5, mid_hz: 2_500.0, ..EqSettings::FLAT };
        let json = serde_json::to_string(&to_session(turned)).unwrap();
        assert_eq!(json, r#"{"low_cut":true,"mid_db":-4.5,"mid_hz":2500.0}"#);
        let back: Option<SessionEq> = serde_json::from_str(&json).unwrap();
        assert_eq!(from_session(back.as_ref()), turned);
        assert_eq!(from_session(None), EqSettings::FLAT, "a file with none did not open flat");
        let out: SessionEq = serde_json::from_str(r#"{"on":false,"high_db":99}"#).unwrap();
        let read = from_session(Some(&out));
        assert!(!read.on && read.high_db == phosphor_dsp::fx::channel_eq::GAIN_RANGE_DB, "{read:?}");
    }
}
