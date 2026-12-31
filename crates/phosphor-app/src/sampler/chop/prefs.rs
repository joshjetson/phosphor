//! The chop settings a player chose last: what the next chop opens with.
//!
//! The chop screen is the auto chop's settings card — its live preview of
//! the cuts is the reason it needs no other — so "the settings chosen
//! before the chop began" are the ones the last chop landed with: how it
//! cut (mode, listen, sensitivity, fit, shortest, the grid's division, the
//! equal count) and how the slices behave (feel). Where they land is not
//! kept — the screen finds free keys itself — nor the replay clip, which
//! follows where the chop came from.
//!
//! A preference of the machine's, kept in `config.json` under `chop` by
//! name, like the browsers' recents; read and written only on a run that
//! writes the player's files, so a test never sees the player's own.

use serde_json::{json, Value};

use super::grid::Division;
use super::land::Feel;
use super::plan::{ChopMode, ChopPlan};
use super::shortest::Shortest;
use super::Band;

const KEY: &str = "chop";

fn mode_key(mode: ChopMode) -> &'static str {
    mode.label()
}

fn band_key(band: Band) -> &'static str {
    match band {
        Band::Full => "full",
        Band::Low => "low",
        Band::Mid => "mid",
        Band::High => "high",
        Band::Pitch => "pitch",
    }
}

fn division_key(division: Division) -> u32 {
    division.per_bar()
}

fn feel_key(feel: Feel) -> &'static str {
    match feel {
        Feel::Break => "break",
        Feel::Melodic => "melodic",
    }
}

/// The settings of `plan` worth keeping, as they are written down.
#[must_use]
pub fn to_json(plan: &ChopPlan) -> Value {
    json!({
        "mode": mode_key(plan.mode),
        "listen": band_key(plan.band),
        "sensitivity": plan.sensitivity,
        "fit": plan.fit,
        "shortest": plan.shortest.key(),
        "every": division_key(plan.division),
        "slices": plan.slices,
        "feel": feel_key(plan.feel),
    })
}

/// Put what `value` remembers onto `plan`. A field missing or unknown —
/// written by another version — leaves the plan's own.
pub fn apply(value: &Value, plan: &mut ChopPlan) {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    if let Some(mode) = text("mode").and_then(|m| ChopMode::ALL.into_iter().find(|&c| mode_key(c) == m)) {
        plan.mode = mode;
    }
    let bands = [Band::Full, Band::Low, Band::Mid, Band::High, Band::Pitch];
    if let Some(band) = text("listen").and_then(|b| bands.into_iter().find(|&c| band_key(c) == b)) {
        plan.band = band;
    }
    if let Some(s) = value.get("sensitivity").and_then(Value::as_f64) {
        plan.sensitivity = (s as f32).clamp(0.0, 1.0);
    }
    if let Some(fit) = value.get("fit") {
        plan.fit = fit.as_u64().map(|n| (n as usize).max(1));
    }
    if let Some(shortest) = text("shortest").and_then(Shortest::from_key) {
        plan.shortest = shortest;
    }
    let divisions = [Division::Bar, Division::Half, Division::Beat, Division::Eighth, Division::Sixteenth];
    if let Some(d) = value.get("every").and_then(Value::as_u64).and_then(|n| divisions.into_iter().find(|d| u64::from(division_key(*d)) == n)) {
        plan.division = d;
    }
    if let Some(n) = value.get("slices").and_then(Value::as_u64) {
        plan.slices = (n as u32).clamp(1, phosphor_plugin::sample::NUM_PADS as u32);
    }
    if let Some(feel) = text("feel").and_then(|f| [Feel::Break, Feel::Melodic].into_iter().find(|&c| feel_key(c) == f)) {
        plan.feel = feel;
    }
}

/// What the last chop landed with, on a run that keeps the player's files.
#[must_use]
pub fn load() -> Option<Value> {
    crate::plugins::armed().then(|| crate::config::read(KEY)).flatten()
}

/// Keep `plan`'s settings for the next chop.
pub fn remember(plan: &ChopPlan) {
    if crate::plugins::armed() {
        crate::config::write(KEY, to_json(plan));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::chop::testkit::{boom_bap, SR};
    use crate::sampler::LayerState;
    use std::path::PathBuf;
    use std::sync::Arc;

    fn plan() -> ChopPlan {
        ChopPlan::new(LayerState::from_wav(PathBuf::from("break.wav"), Arc::new(boom_bap(SR).0))).unwrap()
    }

    /// Every remembered setting comes back as it was set.
    #[test]
    fn the_settings_round_trip() {
        let mut a = plan();
        a.mode = ChopMode::Grid;
        a.band = Band::Pitch;
        a.sensitivity = 0.75;
        a.fit = Some(16);
        a.shortest = Shortest::Sixteenth;
        a.division = Division::Eighth;
        a.slices = 12;
        a.feel = Feel::Melodic;
        let mut b = plan();
        apply(&to_json(&a), &mut b);
        assert_eq!(
            (b.mode, b.band, b.sensitivity, b.fit, b.shortest, b.division, b.slices, b.feel),
            (a.mode, a.band, a.sensitivity, a.fit, a.shortest, a.division, a.slices, a.feel)
        );
    }

    /// What another version wrote, or nothing at all, leaves the defaults.
    #[test]
    fn unknown_or_missing_settings_keep_the_defaults() {
        let before = to_json(&plan());
        let mut p = plan();
        apply(&json!({ "mode": "spiral", "listen": 9, "sensitivity": "loud" }), &mut p);
        assert_eq!(to_json(&p), before);
        assert!(load().is_none(), "a test run read the player's settings");
    }
}
