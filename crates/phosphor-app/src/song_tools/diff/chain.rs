//! An insert chain compared: effects added, removed and moved, switched
//! off or on, and each control that was turned, in its own units.

use crate::lfo::Target;
use crate::state::{FxInstance, TrackState};

use super::Change;

/// How many turned controls one effect's line names before `+n more`.
const NAMED: usize = 4;

/// What a plugin's state that differs with every control where it was is.
pub(super) const RESAVED: &str = "plugin state re-saved (no control moved)";

/// A control's value as the panel shows it: whole when it is, else to two
/// places, with a real minus sign.
pub(super) fn number(value: f32) -> String {
    let text = if (value - value.round()).abs() < 0.005 {
        format!("{}", value.round() as i64)
    } else {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').to_string()
    };
    text.strip_prefix('-').map_or(text.clone(), |rest| format!("\u{2212}{rest}"))
}

/// The rows of `a` and `b` that are one effect left in place: the longest
/// run of effects of the same kind in the same order.
fn kept(a: &[FxInstance], b: &[FxInstance]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut table = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if a[i].fx_type == b[j].fx_type { table[i + 1][j + 1] + 1 } else { table[i + 1][j].max(table[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut pairs) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i].fx_type == b[j].fx_type {
            pairs.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if table[i + 1][j] >= table[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    pairs
}

/// What changed in one effect kept in place, as `dly time 250 → 375 ms,
/// dly fdbk 40 → 55 %`, the slot read on `track` (the later song's).
fn turned(track: &TrackState, slot: usize, a: &FxInstance, b: &FxInstance) -> Option<String> {
    let mut named = Vec::new();
    let mut more = 0;
    for (param, (x, y)) in a.params.iter().zip(&b.params).enumerate() {
        if x == y {
            continue;
        }
        if named.len() == NAMED {
            more += 1;
            continue;
        }
        let name = crate::lfo::name(track, Target::Effect { slot, param });
        let unit = crate::fx::param_info(b.fx_type, param).map_or("", |info| info.unit);
        let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
        named.push(format!("{name} {} \u{2192} {}{unit}", number(*x), number(*y)));
    }
    // A panel of another length: no control to name, but not the same
    // settings. A plugin's saved state alone: a plugin writes its state
    // afresh at every save, so with no control moved that is all it says.
    if named.is_empty() && more == 0 {
        if a.params.len() != b.params.len() {
            return Some(format!("{} settings changed", b.fx_type.label()));
        }
        if a.plugin != b.plugin {
            return Some(format!("{} {}", b.fx_type.label(), RESAVED));
        }
    }
    if more > 0 {
        named.push(format!("+{more} more"));
    }
    (!named.is_empty()).then(|| named.join(", "))
}

/// Every change from chain `a` to chain `b`, whose track in the later song
/// is `track` (for the names of its controls).
pub(super) fn compare(track: &TrackState, a: &[FxInstance], b: &[FxInstance]) -> Vec<Change> {
    let mut pairs = kept(a, b);
    let mut removed: Vec<usize> = (0..a.len()).filter(|i| !pairs.iter().any(|p| p.0 == *i)).collect();
    let added: Vec<usize> = (0..b.len()).filter(|j| !pairs.iter().any(|p| p.1 == *j)).collect();
    let mut changes = Vec::new();
    for &j in &added {
        // Taken out of one place and put in another: the same effect,
        // moved, and whatever was turned on it said below.
        if let Some(at) = removed.iter().position(|&i| a[i].fx_type == b[j].fx_type) {
            pairs.push((removed.remove(at), j));
            changes.push(Change::new("effect", format!("{} moved to slot {}", b[j].fx_type.label(), j + 1)));
        } else {
            changes.push(Change::new("effect", format!("+ {} (slot {})", b[j].fx_type.label(), j + 1)));
        }
    }
    for &i in &removed {
        changes.push(Change::new("effect", format!("\u{2212} {}", a[i].fx_type.label())));
    }
    for &(i, j) in &pairs {
        let (x, y) = (&a[i], &b[j]);
        if x.bypass != y.bypass {
            let now = if y.bypass { "bypassed" } else { "back on" };
            changes.push(Change::new("effect", format!("{} {now}", y.fx_type.label())));
        }
        if x.preset != y.preset {
            let name = |fx: &FxInstance| fx.preset.as_ref().map_or_else(|| "none".to_string(), crate::sound_ref::SoundRef::name);
            changes.push(Change::new("effect", format!("{} preset {} \u{2192} {}", y.fx_type.label(), name(x), name(y))));
        }
        if let Some(words) = turned(track, j, x, y) {
            changes.push(Change::new("effect", words));
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plugin's state that differs with every control where it was is
    /// said as the re-save it is, not as a change of sound.
    #[test]
    fn a_plugin_state_alone_is_a_resave() {
        use crate::plugins::PluginSlot;
        use crate::state::FxType;
        let slot = |byte: u8| PluginSlot { state: std::sync::Arc::from(vec![byte]), controller: std::sync::Arc::from(Vec::new()), live: None };
        let mut a = FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay));
        a.plugin = Some(slot(1));
        let mut b = a.clone();
        b.plugin = Some(slot(2));
        let track = crate::song_tools::testkit::synth("t", &[60], 1);
        let said: Vec<String> = compare(&track, &[a.clone()], &[b.clone()]).into_iter().map(|c| c.text).collect();
        assert_eq!(said, [format!("delay {RESAVED}")]);
        b.params[0] += 10.0;
        let said: Vec<String> = compare(&track, &[a], &[b]).into_iter().map(|c| c.text).collect();
        assert_eq!(said.len(), 1);
        assert!(!said[0].contains("re-saved"), "{said:?}");
    }

    #[test]
    fn values_read_as_the_panel_shows_them() {
        assert_eq!(number(250.0), "250");
        assert_eq!(number(-6.5), "\u{2212}6.5");
        assert_eq!(number(0.25), "0.25");
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(2.999), "3");
    }
}
