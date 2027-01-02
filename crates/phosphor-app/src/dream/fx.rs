//! A Dream layer's own effects and sends, the screen-free half.
//!
//! A layer's effects are the very slots a track's insert chain keeps —
//! [`FxInstance`]s, stored the way a song stores a chain — and are edited
//! with the track's own rack, panels and effects browser (see
//! `NavState::fx_chain_here`). Up to [`LAYER_FX_SLOTS`] of them: a short
//! chain a part, as a Kronos or a Nord keeps one, which four layers and a
//! Raspberry Pi can carry.
//!
//! Its sends are kept by the return's letter — A, B, C, by place — so a
//! patch carried into another song sends to that song's A and B; a letter
//! the song has no return for keeps its level and sends nowhere until it
//! has one.
//!
//! Some effects stay on the track: a plugin, which lives on its track; one
//! that holds its sound back even a little, which would put the layer out
//! of time with the others beside it, the mix's delay compensation being a
//! track's; a vocoder, whose voice is another track. A
//! hardware layer's sound never comes into Phosphor, so it takes none.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Layer, Source};
use crate::state::{FxInstance, FxType};

/// Most effects on one layer.
pub const LAYER_FX_SLOTS: usize = 3;

/// Why `fx_type` cannot go on `layer`, in words — or `None` when it can.
/// Asked by every road an effect reaches a layer by: the browser's rows,
/// its Enter, a paste.
#[must_use]
pub fn refused(layer: &Layer, fx_type: FxType) -> Option<String> {
    if matches!(layer.source, Source::External(_)) || fx_type.plugin().is_some() {
        return Some(plugins_refused(layer));
    }
    if fx_type == FxType::Vocoder {
        return Some("a vocoder needs a voice \u{b7} put it on the track's rack".into());
    }
    // Any hold-back at all: the layers beside it play on time, and the
    // mix's delay compensation is a track's, not a layer's.
    if crate::fx::reach_of(fx_type, 44_100) > 0 {
        return Some(format!("{} holds its sound back \u{b7} put it on the track's rack", fx_type.label()));
    }
    if !crate::fx::is_built(fx_type) {
        return Some(format!("{} is not built yet", fx_type.label()));
    }
    None
}

/// What the plugins offered to `layer` are told — and any effect, on a
/// hardware layer.
#[must_use]
pub fn plugins_refused(layer: &Layer) -> String {
    if matches!(layer.source, Source::External(_)) {
        "a hardware layer's sound never comes in \u{b7} put effects on a track".into()
    } else {
        "plugins go on the track's rack \u{b7} layers take the built-in effects".into()
    }
}

/// Put `instance` on `layer` at its canonical place, as a track's chain
/// takes a new effect. Answers where it went, or why not.
pub fn add(layer: &mut Layer, instance: FxInstance) -> Result<usize, String> {
    let at = crate::fx::insert_position(&layer.fx, instance.fx_type);
    put(layer, at, instance)
}

/// Put `instance` on `layer` at slot `at` — a paste after the cursor.
/// Answers where it went, or why not.
pub fn put(layer: &mut Layer, at: usize, instance: FxInstance) -> Result<usize, String> {
    if let Some(why) = refused(layer, instance.fx_type) {
        return Err(why);
    }
    if layer.fx.len() >= LAYER_FX_SLOTS {
        return Err(format!("{LAYER_FX_SLOTS} effects a layer is the most \u{b7} d one first"));
    }
    let at = at.min(layer.fx.len());
    // A layer's effects hear the layer: a copied slot's key stays behind,
    // and its meters are the running effect's, attached when it is built.
    layer.fx.insert(at, FxInstance { gr: None, bands: None, key: crate::sidechain::SlotKey::default(), ..instance });
    Ok(at)
}

/// Layer `l`'s send into the return lettered by `place` (0 is A).
#[must_use]
pub fn send(l: &Layer, place: usize) -> f32 {
    l.sends.get(place).copied().unwrap_or(0.0)
}

/// Set it, held to 0..=1; the list is kept no longer than its last open
/// send, so a layer that sends nowhere saves nothing.
pub fn set_send(l: &mut Layer, place: usize, gain: f32) {
    let gain = if gain.is_nan() { 0.0 } else { gain.clamp(0.0, 1.0) };
    if l.sends.len() <= place {
        l.sends.resize(place + 1, 0.0);
    }
    l.sends[place] = gain;
    while l.sends.last() == Some(&0.0) {
        l.sends.pop();
    }
}

/// What the layer table's `fx` cell reads: how many effects, then the
/// letters it sends to — `2·AB`, `1`, `·A` — or a dash for neither.
#[must_use]
pub fn cell(l: &Layer) -> String {
    let letters: String = l
        .sends
        .iter()
        .enumerate()
        .filter(|(_, &g)| g > 0.0)
        .map(|(place, _)| crate::state::returns::place_letter(place))
        .collect();
    match (l.fx.len(), letters.is_empty()) {
        (0, true) => "\u{2014}".into(),
        (0, false) => format!("\u{b7}{letters}"),
        (n, true) => n.to_string(),
        (n, false) => format!("{n}\u{b7}{letters}"),
    }
}

/// How a layer's effects are written: as a song writes a chain.
pub(super) fn save<S: Serializer>(chain: &[FxInstance], to: S) -> Result<S::Ok, S::Error> {
    crate::session::chain_to_session(chain).serialize(to)
}

/// How they come back: every slot kept, one this build cannot make passing
/// the sound through, as a song's chain does.
pub(super) fn load<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<FxInstance>, D::Error> {
    let stored = Vec::<crate::session::SessionFx>::deserialize(from)?;
    Ok(crate::session::chain_from_session(&stored).0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstrumentType;

    fn layer() -> Layer {
        crate::dream::tests::factory_layer(InstrumentType::Juno60, 0)
    }

    /// Three effects a layer, each at its canonical place; the fourth, a
    /// plugin, a latent one and a vocoder are refused in words.
    #[test]
    fn a_layer_takes_three_built_in_effects() {
        let mut l = layer();
        let new = |fx| FxInstance::new(fx, crate::fx::default_params(fx));
        assert_eq!(add(&mut l, new(FxType::Reverb)), Ok(0));
        assert_eq!(add(&mut l, new(FxType::Eq)), Ok(0), "the EQ did not go before the reverb");
        assert!(add(&mut l, new(FxType::Limiter)).unwrap_err().contains("holds its sound back"));
        assert!(add(&mut l, new(FxType::Saturator)).unwrap_err().contains("holds its sound back"));
        // Tune too: and a layer's chain hears no chords to follow.
        assert!(add(&mut l, new(FxType::Tune)).unwrap_err().contains("holds its sound back"));
        assert!(add(&mut l, new(FxType::Vocoder)).unwrap_err().contains("voice"));
        assert_eq!(add(&mut l, new(FxType::Delay)).map(|_| l.fx.len()), Ok(3));
        assert!(add(&mut l, new(FxType::Tape)).unwrap_err().contains("most"));
        let mut ext = Layer::new(Source::External(crate::midi_out::External::default()));
        assert!(add(&mut ext, new(FxType::Eq)).unwrap_err().contains("hardware"));
    }

    /// Sends by letter: the list is as long as its last open send.
    #[test]
    fn sends_keep_to_their_letters() {
        let mut l = layer();
        assert_eq!(cell(&l), "\u{2014}");
        set_send(&mut l, 1, 0.5);
        assert_eq!(l.sends, vec![0.0, 0.5]);
        assert_eq!(cell(&l), "\u{b7}B");
        set_send(&mut l, 1, 0.0);
        assert!(l.sends.is_empty());
        set_send(&mut l, 0, 2.0);
        assert_eq!(send(&l, 0), 1.0);
        assert_eq!(send(&l, 5), 0.0);
    }
}
