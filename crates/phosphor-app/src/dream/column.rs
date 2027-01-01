//! The layer table's columns: what each reads, and what a press does.
//!
//! `#  sound  keys  plays  vel  vol  pan  ped`, the daw-expert's table. A
//! column held with Enter is turned with h/l and H/L; keys and velocity
//! take the right-left trick (h/l the low edge, H/L the high one), as a
//! clip's edges do. Moving a zone's edges keeps its shift: the keys under
//! the player's hands keep their pitch, and "plays" follows the zone.

use phosphor_core::dream::Field;

use super::snapshot::{set_value, value};
use super::{note_name, Layer, Source};

/// One column of the layer table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Column {
    #[default]
    Sound,
    Keys,
    Plays,
    Vel,
    Vol,
    Pan,
    Ped,
    /// Whether the layer holds its notes after the keys let go: Enter
    /// toggles it, as it does the pedal.
    Hold,
    /// Its own effects and sends: Enter opens them in the track's rack.
    Fx,
}

impl Column {
    pub const ALL: [Self; 9] =
        [Self::Sound, Self::Keys, Self::Plays, Self::Vel, Self::Vol, Self::Pan, Self::Ped, Self::Hold, Self::Fx];

    /// Its heading.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Keys => "keys",
            Self::Plays => "plays",
            Self::Vel => "vel",
            Self::Vol => "vol",
            Self::Pan => "pan",
            Self::Ped => "ped",
            Self::Hold => "hld",
            Self::Fx => "fx",
        }
    }

    /// The column beside it, stopping at the ends.
    #[must_use]
    pub fn beside(self, right: bool) -> Self {
        let at = Self::ALL.iter().position(|c| *c == self).unwrap_or(0);
        let to = if right { (at + 1).min(Self::ALL.len() - 1) } else { at.saturating_sub(1) };
        Self::ALL[to]
    }

    /// What one press of h/l (`big` false) or H/L (`big` true) turns, and
    /// by how much: the right-left trick picks the edge on keys and
    /// velocity; elsewhere the capital is the bigger step.
    #[must_use]
    pub const fn step(self, big: bool) -> Option<(Field, i32)> {
        Some(match (self, big) {
            (Self::Keys, false) => (Field::Low, 1),
            (Self::Keys, true) => (Field::High, 1),
            (Self::Plays, false) => (Field::Shift, 1),
            (Self::Plays, true) => (Field::Shift, 12),
            (Self::Vel, false) => (Field::VelLow, 1),
            (Self::Vel, true) => (Field::VelHigh, 1),
            (Self::Vol, false) => (Field::Db, 1),
            (Self::Vol, true) => (Field::Db, 6),
            (Self::Pan, false) => (Field::Pan, 1),
            (Self::Pan, true) => (Field::Pan, 10),
            (Self::Ped, _) => (Field::Pedal, 1),
            // The hold is a switch of the layer's own, not a zone's, and
            // the effects open in the rack: neither turns.
            (Self::Sound | Self::Hold | Self::Fx, _) => return None,
        })
    }

    /// Turn `layer` by one press: `up` is l/L. Answers the field it moved,
    /// or `None` when nothing moved — at an end, or a column that does not
    /// turn. A hardware layer's level and pan are its synth's own.
    pub fn press(self, layer: &mut Layer, up: bool, big: bool) -> Option<Field> {
        let (field, by) = self.step(big)?;
        if matches!(layer.source, Source::External(_)) && matches!(self, Self::Vol | Self::Pan) {
            return None;
        }
        let now = value(layer, field);
        let to = if field == Field::Pedal { 1 - now } else { now + if up { by } else { -by } };
        set_value(layer, field, to);
        (value(layer, field) != now).then_some(field)
    }

    /// What the cell reads.
    #[must_use]
    pub fn text(self, layer: &Layer) -> String {
        let v = |field| value(layer, field);
        let hardware = matches!(layer.source, Source::External(_));
        match self {
            Self::Sound => layer.label(),
            Self::Keys => format!("{}\u{2013}{}", note_name(v(Field::Low)), note_name(v(Field::High))),
            // The notes the synth is sent: a zone shifted past an end of
            // the keyboard reads to that end, the keys beyond it silent.
            Self::Plays => {
                let shift = v(Field::Shift);
                let sent = |key: i32| note_name((key + shift).clamp(0, 127));
                format!("{}\u{2013}{} {shift:+}", sent(v(Field::Low)), sent(v(Field::High)))
            }
            Self::Vel => format!("{}\u{2013}{}", v(Field::VelLow), v(Field::VelHigh)),
            Self::Vol if hardware => "\u{2014}".to_string(),
            Self::Vol if layer.mix.muted => "mute".to_string(),
            Self::Vol => format!("{}dB", v(Field::Db)),
            Self::Pan if hardware => "\u{2014}".to_string(),
            Self::Pan => crate::format::pan_label(v(Field::Pan) as f32 / 50.0),
            Self::Ped => if layer.mix.pedal { "on" } else { "off" }.to_string(),
            Self::Hold => if layer.mix.hold { "on" } else { "\u{2014}" }.to_string(),
            Self::Fx => super::fx::cell(layer),
        }
    }

    /// What the status line says about the cell, in full: "layer 1 · keys
    /// C1–B2 play C3–B4 (+24)".
    #[must_use]
    pub fn words(self, number: usize, layer: &Layer) -> String {
        let head = format!("layer {number} \u{b7} ");
        match self {
            Self::Keys | Self::Plays => {
                let shift = value(layer, Field::Shift);
                let plays = Self::Plays.text(layer);
                let range = plays.split(' ').next().unwrap_or_default();
                format!("{head}keys {} play {range} ({shift:+})", Self::Keys.text(layer))
            }
            other => format!("{head}{} {}", other.label(), other.text(layer)),
        }
    }

    /// The keys of a held column, as the hint bar lists them.
    #[must_use]
    pub const fn held_keys(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Keys | Self::Vel => &[("hl", "low edge"), ("H/L", "high edge"), ("esc", "done")],
            Self::Plays => &[("hl", "semitone"), ("H/L", "octave"), ("esc", "done")],
            Self::Vol => &[("hl", "1 dB"), ("H/L", "6 dB"), ("esc", "done")],
            Self::Pan => &[("hl", "1"), ("H/L", "10"), ("esc", "done")],
            Self::Ped | Self::Sound | Self::Hold | Self::Fx => &[("esc", "done")],
        }
    }

    /// The same keys in a sentence, for the moment a column is held.
    #[must_use]
    pub fn held_hint(self) -> String {
        self.held_keys().iter().map(|(key, word)| format!("{key} {word}")).collect::<Vec<_>>().join(" \u{b7} ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer() -> Layer {
        crate::dream::tests::factory_layer(crate::state::InstrumentType::Rhodes, 0)
    }

    /// The right-left trick: h/l the low edge, H/L the high; the shift
    /// stays where it was, so "plays" follows the zone.
    #[test]
    fn keys_move_their_edges_and_plays_follows() {
        let mut l = layer();
        set_value(&mut l, Field::Shift, 24);
        set_value(&mut l, Field::High, 47);
        assert_eq!(Column::Keys.press(&mut l, false, true), Some(Field::High));
        assert_eq!(Column::Keys.text(&l), "C-1\u{2013}A#2");
        assert_eq!(value(&l, Field::Shift), 24);
        assert!(Column::Plays.text(&l).ends_with("+24"));
        assert_eq!(Column::Keys.press(&mut l, false, false), None, "the low edge is at the bottom");
    }

    #[test]
    fn plays_steps_a_semitone_or_an_octave() {
        let mut l = layer();
        Column::Plays.press(&mut l, true, true);
        Column::Plays.press(&mut l, false, false);
        assert_eq!(value(&l, Field::Shift), 11);
    }

    /// The pedal column toggles; a hardware layer's level is its synth's.
    #[test]
    fn the_pedal_toggles_and_hardware_keeps_its_level() {
        let mut l = layer();
        Column::Ped.press(&mut l, true, false);
        assert!(!l.mix.pedal);
        let mut ext = Layer::new(Source::External(crate::midi_out::External::default()));
        assert_eq!(Column::Vol.press(&mut ext, true, false), None);
        assert_eq!(Column::Vol.text(&ext), "\u{2014}");
    }
}
