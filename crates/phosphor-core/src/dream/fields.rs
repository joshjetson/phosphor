//! A Dream Synth's controls: each layer's zone and mix, as the normalised
//! parameters the host takes through `SetParameter`.
//!
//! Every field is a whole number in a fixed range, stored as its share of
//! that range: `(x - min) / (max - min)`. Read back with a round, so every
//! whole number survives the trip exactly — a key zone that came back one
//! semitone off would move a split under the player's hands. The one table
//! below is both directions; the panel, the session and the engine all
//! read it.

use super::MAX_LAYERS;
use crate::fx::MAX_RETURNS;

/// One control of a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Field {
    /// The lowest key the layer answers.
    Low,
    /// The highest key it answers.
    High,
    /// Semitones added to what it plays.
    Shift,
    /// The softest velocity it answers.
    VelLow,
    /// The hardest.
    VelHigh,
    /// Its level, in whole dB.
    Db,
    /// −50 left to 50 right.
    Pan,
    /// Whether the sustain pedal holds it: 0 or 1.
    Pedal,
    /// Whether it is muted: 0 or 1.
    Mute,
}

/// Controls per layer.
pub const FIELDS: usize = 9;

/// Every control the host has.
pub const PARAMS: usize = MAX_LAYERS * FIELDS;

impl Field {
    pub const ALL: [Self; FIELDS] =
        [Self::Low, Self::High, Self::Shift, Self::VelLow, Self::VelHigh, Self::Db, Self::Pan, Self::Pedal, Self::Mute];

    /// The whole numbers it takes, lowest and highest.
    #[must_use]
    pub const fn range(self) -> (i32, i32) {
        match self {
            Self::Low | Self::High => (0, 127),
            Self::Shift => (-48, 48),
            Self::VelLow | Self::VelHigh => (1, 127),
            Self::Db => (-48, 6),
            Self::Pan => (-50, 50),
            Self::Pedal | Self::Mute => (0, 1),
        }
    }

    /// What a new layer starts on: every key and velocity, where played, at
    /// its own level, in the middle, held by the pedal, sounding.
    #[must_use]
    pub const fn default_value(self) -> i32 {
        match self {
            Self::Low | Self::Shift | Self::Db | Self::Pan | Self::Mute => 0,
            Self::High | Self::VelHigh => 127,
            Self::VelLow | Self::Pedal => 1,
        }
    }

    /// Its short name, for a parameter list and an automation lane.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Low => "keys low",
            Self::High => "keys high",
            Self::Shift => "plays",
            Self::VelLow => "vel low",
            Self::VelHigh => "vel high",
            Self::Db => "volume",
            Self::Pan => "pan",
            Self::Pedal => "pedal",
            Self::Mute => "mute",
        }
    }

    /// `value` as the share of the range the parameter stores.
    #[must_use]
    pub fn encode(self, value: i32) -> f32 {
        let (lo, hi) = self.range();
        (f64::from(value.clamp(lo, hi) - lo) / f64::from(hi - lo)) as f32
    }

    /// The whole number a stored share stands for.
    #[must_use]
    pub fn decode(self, stored: f32) -> i32 {
        let (lo, hi) = self.range();
        let share = if stored.is_nan() { 0.0 } else { f64::from(stored.clamp(0.0, 1.0)) };
        lo + (share * f64::from(hi - lo)).round() as i32
    }
}

/// Every parameter's name, as a panel list and an automation lane show it:
/// spelled out because the names are `'static` everywhere they are read.
pub const NAMES: [&str; PARAMS] = [
    "layer 1 keys low", "layer 1 keys high", "layer 1 plays", "layer 1 vel low", "layer 1 vel high",
    "layer 1 volume", "layer 1 pan", "layer 1 pedal", "layer 1 mute",
    "layer 2 keys low", "layer 2 keys high", "layer 2 plays", "layer 2 vel low", "layer 2 vel high",
    "layer 2 volume", "layer 2 pan", "layer 2 pedal", "layer 2 mute",
    "layer 3 keys low", "layer 3 keys high", "layer 3 plays", "layer 3 vel low", "layer 3 vel high",
    "layer 3 volume", "layer 3 pan", "layer 3 pedal", "layer 3 mute",
    "layer 4 keys low", "layer 4 keys high", "layer 4 plays", "layer 4 vel low", "layer 4 vel high",
    "layer 4 volume", "layer 4 pan", "layer 4 pedal", "layer 4 mute",
];

/// Where layer `layer`'s `field` sits among the host's parameters.
#[must_use]
pub const fn index(layer: usize, field: Field) -> usize {
    layer * FIELDS + field as usize
}

/// Which layer and control parameter `index` is.
#[must_use]
pub fn of_index(index: usize) -> Option<(usize, Field)> {
    (index < PARAMS).then(|| (index / FIELDS, Field::ALL[index % FIELDS]))
}

// ── After the zones: each layer's hold, then its sends ──
//
// Kept past the first block, so every index a song or a lane named before
// they existed still names the same control. Neither is a whole number
// squeezed into a share: a hold is on at a half and over, and a send is
// the linear gain the mixer's own sends take, 0 (off) to 1.

/// Where layer `layer`'s hold is: its notes kept sounding after the keys
/// let go, until the next chord or hold is let go.
#[must_use]
pub const fn hold(layer: usize) -> usize {
    PARAMS + layer
}

/// Where layer `layer`'s send into return slot `slot` is.
#[must_use]
pub const fn send(layer: usize, slot: usize) -> usize {
    PARAMS + MAX_LAYERS + layer * MAX_RETURNS + slot
}

/// The whole block: the zones and mixes, the holds, the sends.
pub const BLOCK: usize = send(MAX_LAYERS, 0);

/// What a control past the zones is: a layer's hold, or its send into a
/// return slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    Hold(usize),
    Send(usize, usize),
}

/// Which of the holds and sends parameter `index` is.
#[must_use]
pub const fn extra_of(index: usize) -> Option<Extra> {
    if index < PARAMS || index >= BLOCK {
        None
    } else if index < PARAMS + MAX_LAYERS {
        Some(Extra::Hold(index - PARAMS))
    } else {
        let at = index - PARAMS - MAX_LAYERS;
        Some(Extra::Send(at / MAX_RETURNS, at % MAX_RETURNS))
    }
}

/// What parameter `index` is, for the host and a patch alike.
#[must_use]
pub(crate) fn info(index: usize) -> Option<phosphor_plugin::ParameterInfo> {
    let info = |name: String, max: f32| phosphor_plugin::ParameterInfo { name, min: 0.0, max, default: 0.0, unit: String::new() };
    match extra_of(index) {
        Some(Extra::Hold(layer)) => return Some(info(format!("layer {} hold", layer + 1), 1.0)),
        Some(Extra::Send(layer, slot)) => return Some(info(format!("layer {} send {}", layer + 1, slot + 1), 1.0)),
        None => {}
    }
    let (_, field) = of_index(index)?;
    let (min, max) = field.range();
    Some(phosphor_plugin::ParameterInfo {
        name: NAMES[index].to_string(),
        min: min as f32,
        max: max as f32,
        default: field.default_value() as f32,
        unit: String::new(),
    })
}

/// The host's whole parameter block at its defaults: every key, no hold,
/// no send.
#[must_use]
pub fn defaults() -> [f32; BLOCK] {
    std::array::from_fn(|i| match of_index(i) {
        Some((_, field)) => field.encode(field.default_value()),
        None => 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every whole number of every field comes back as itself.
    #[test]
    fn every_value_round_trips() {
        for field in Field::ALL {
            let (lo, hi) = field.range();
            for v in lo..=hi {
                assert_eq!(field.decode(field.encode(v)), v, "{field:?} {v}");
            }
            assert_eq!(field.decode(field.encode(hi + 9)), hi);
            assert_eq!(field.decode(f32::NAN), lo);
        }
    }

    #[test]
    fn indices_walk_layers_then_fields() {
        assert_eq!(index(0, Field::Low), 0);
        assert_eq!(index(1, Field::Low), FIELDS);
        assert_eq!(of_index(index(3, Field::Mute)), Some((3, Field::Mute)));
        assert_eq!(of_index(PARAMS), None);
        assert_eq!(Field::High.decode(defaults()[index(2, Field::High)]), 127);
    }

    /// The holds and sends come after every index a song saved before
    /// them, and each is found again from its place.
    #[test]
    fn the_extras_keep_the_old_indices() {
        assert_eq!(hold(0), PARAMS, "a hold moved an old control");
        assert_eq!(extra_of(hold(3)), Some(Extra::Hold(3)));
        assert_eq!(extra_of(send(2, 5)), Some(Extra::Send(2, 5)));
        assert_eq!(extra_of(send(MAX_LAYERS - 1, MAX_RETURNS - 1)), Some(Extra::Send(MAX_LAYERS - 1, MAX_RETURNS - 1)));
        assert_eq!(BLOCK, send(MAX_LAYERS - 1, MAX_RETURNS - 1) + 1);
        assert_eq!(extra_of(PARAMS - 1), None);
        assert_eq!(extra_of(BLOCK), None);
        assert!(defaults()[PARAMS..].iter().all(|&v| v == 0.0));
    }

    /// The spelled-out names say what the table says.
    #[test]
    fn names_match_the_table() {
        for (i, name) in NAMES.iter().enumerate() {
            let (layer, field) = of_index(i).unwrap();
            assert_eq!(*name, format!("layer {} {}", layer + 1, field.name()));
        }
    }
}
