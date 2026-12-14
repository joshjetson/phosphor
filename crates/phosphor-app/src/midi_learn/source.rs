//! Where a learned control comes from, and what its messages say.
//!
//! A control is known by the port it arrives on, its channel and its number:
//! CC 74 on channel 1 of "MiniLab" is one knob, and CC 74 on the keyboard
//! beside it is another. The port is kept by name, so a controller pulled out
//! and plugged back in is the same controller.
//!
//! **Absolute or relative.** Most knobs send where they are, 0-127. Endless
//! encoders send which way they turned instead, in one of two common
//! spellings: 64 plus or minus the clicks, or 1 for up and 127 for down. A
//! controller does not say which it is, but a relative encoder gives itself
//! away within a turn or two: an absolute knob only speaks when it moves, so
//! it never sends the same value twice running, while an encoder turned
//! slowly sends the same byte over and over. A fresh binding is watched for
//! that tell ([`Style::Unsure`]) and settles one way or the other; until it
//! does it is read as absolute, and the pickup keeps a misread from moving
//! anything.

use phosphor_midi::MidiMessageType;
use serde::{Deserialize, Serialize};

/// What kind of message a control sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A control change: a knob, a fader, an encoder, or a button that sends
    /// one.
    Cc,
    /// A note: a pad or a key.
    Note,
}

/// One control on one controller.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Source {
    /// The port's name, as the system lists it.
    pub port: String,
    /// 0-15; channel 1 is 0.
    pub channel: u8,
    pub kind: Kind,
    /// The CC number or the note.
    pub number: u8,
}

/// What one message from a source says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A control change's value — a position or a turn, as the source's
    /// [`Style`] reads it.
    Value(u8),
    /// A pad or key went down.
    Press,
    /// ...and came back up.
    Release,
}

impl Source {
    /// The control a message came from, and what it said. `None` for the
    /// messages nothing can be learned from: pitch bend, pressure, program
    /// changes.
    #[must_use]
    pub fn of(port: &str, message: MidiMessageType) -> Option<(Self, Input)> {
        let (channel, kind, number, input) = match message {
            MidiMessageType::ControlChange { channel, controller, value } => {
                (channel, Kind::Cc, controller, Input::Value(value))
            }
            MidiMessageType::NoteOn { channel, note, velocity } if velocity > 0 => {
                (channel, Kind::Note, note, Input::Press)
            }
            MidiMessageType::NoteOn { channel, note, .. }
            | MidiMessageType::NoteOff { channel, note, .. } => {
                (channel, Kind::Note, note, Input::Release)
            }
            _ => return None,
        };
        Some((Self { port: port.to_string(), channel: channel & 0x0F, kind, number: number & 0x7F }, input))
    }

    /// How the player reads it: "CC 74 on MiniLab", "pad C1 on MPK mini" —
    /// with the channel when it is not the first, since that is the one
    /// nobody has changed.
    #[must_use]
    pub fn label(&self) -> String {
        let what = match self.kind {
            Kind::Cc => format!("CC {}", self.number),
            Kind::Note => format!("pad {}", phosphor_midi::note::note_name(self.number)),
        };
        let channel = if self.channel == 0 { String::new() } else { format!(" ch {}", self.channel + 1) };
        format!("{what}{channel} on {}", self.port)
    }
}

/// How a control change's value is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    /// Freshly learned and still being watched: read as absolute until it
    /// gives itself away as an encoder or has spoken often enough to be
    /// trusted as a knob.
    #[default]
    Unsure,
    /// A knob or fader: the value is where it is.
    Absolute,
    /// An encoder that sends 64 plus or minus the clicks turned.
    Offset,
    /// An encoder that sends the clicks as a signed byte: 1 is one up, 127
    /// one down.
    Signed,
}

/// What a value asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Go to this position of 0-127.
    To(u8),
    /// Step this many clicks, up or down.
    By(i32),
}

/// How many messages a fresh binding is watched for before it is settled as
/// an absolute knob. An encoder gives itself away on its second click.
pub const WATCH: u8 = 8;

impl Style {
    /// Read one value.
    #[must_use]
    pub fn read(self, value: u8) -> Move {
        let value = i32::from(value & 0x7F);
        match self {
            Self::Unsure | Self::Absolute => Move::To(value as u8),
            Self::Offset => Move::By(value - 64),
            Self::Signed => Move::By(if value < 64 { value } else { value - 128 }),
        }
    }

    /// The relative spelling a byte sent twice running belongs to, if it
    /// looks like a slow turn of one: a few clicks either side of 64, or a
    /// few either side of zero.
    fn relative_for(value: u8) -> Option<Self> {
        match value {
            57..=63 | 65..=71 => Some(Self::Offset),
            1..=7 | 121..=127 => Some(Self::Signed),
            _ => None,
        }
    }

    /// Whether this reads positions rather than turns.
    #[must_use]
    pub fn is_absolute(self) -> bool {
        matches!(self, Self::Unsure | Self::Absolute)
    }
}

/// What a fresh binding has said so far. Not kept anywhere: what it
/// concludes is, in the binding's [`Style`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Watch {
    last: Option<u8>,
    seen: u8,
}

impl Watch {
    /// Read `value` in `style`, settling an unsure style on the way. The
    /// flag says the style changed, so the binding is worth saving.
    pub fn read(&mut self, style: &mut Style, value: u8) -> (Move, bool) {
        let mut settled = false;
        if *style == Style::Unsure {
            self.seen = self.seen.saturating_add(1);
            if let Some(relative) = Style::relative_for(value).filter(|_| self.last == Some(value)) {
                *style = relative;
                settled = true;
            } else if self.seen >= WATCH {
                *style = Style::Absolute;
                settled = true;
            }
            self.last = Some(value);
        }
        (style.read(value), settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_all(values: &[u8]) -> (Style, Vec<Move>) {
        let mut style = Style::Unsure;
        let mut watch = Watch::default();
        let moves = values.iter().map(|&v| watch.read(&mut style, v).0).collect();
        (style, moves)
    }

    #[test]
    fn a_control_change_a_note_and_its_release_are_sources() {
        let cc = MidiMessageType::ControlChange { channel: 1, controller: 74, value: 90 };
        let (source, input) = Source::of("MiniLab", cc).unwrap();
        assert_eq!(source, Source { port: "MiniLab".into(), channel: 1, kind: Kind::Cc, number: 74 });
        assert_eq!(input, Input::Value(90));
        let on = MidiMessageType::NoteOn { channel: 9, note: 36, velocity: 100 };
        assert_eq!(Source::of("MPK", on).unwrap().1, Input::Press);
        let silent_on = MidiMessageType::NoteOn { channel: 9, note: 36, velocity: 0 };
        assert_eq!(Source::of("MPK", silent_on).unwrap().1, Input::Release, "velocity 0 is a release");
        let bend = MidiMessageType::PitchBend { channel: 0, value: 9000 };
        assert!(Source::of("MPK", bend).is_none(), "the bender is the instrument's, not learnable");
    }

    #[test]
    fn a_source_reads_as_the_player_would_say_it() {
        let knob = Source { port: "MiniLab".into(), channel: 0, kind: Kind::Cc, number: 74 };
        assert_eq!(knob.label(), "CC 74 on MiniLab");
        let pad = Source { port: "MPK".into(), channel: 9, kind: Kind::Note, number: 36 };
        assert_eq!(pad.label(), "pad C2 ch 10 on MPK");
    }

    #[test]
    fn an_absolute_knob_is_where_it_is_and_settles_as_one() {
        let (style, moves) = read_all(&[10, 11, 12, 14, 15, 17, 20, 22, 25]);
        assert_eq!(style, Style::Absolute);
        assert_eq!(moves[0], Move::To(10));
        assert_eq!(moves[8], Move::To(25));
    }

    #[test]
    fn an_offset_encoder_gives_itself_away_on_its_second_click() {
        let (style, moves) = read_all(&[65, 65, 65, 63]);
        assert_eq!(style, Style::Offset);
        assert_eq!(moves[2], Move::By(1));
        assert_eq!(moves[3], Move::By(-1));
    }

    #[test]
    fn a_signed_encoder_gives_itself_away_too() {
        let (style, moves) = read_all(&[127, 127, 1, 2]);
        assert_eq!(style, Style::Signed);
        assert_eq!(moves[1], Move::By(-1));
        assert_eq!(moves[2], Move::By(1));
        assert_eq!(moves[3], Move::By(2));
    }

    /// A knob parked mid-travel and nudged back and forth never repeats a
    /// value back to back, so it is never taken for an encoder.
    #[test]
    fn a_wobbling_knob_is_not_an_encoder() {
        let (style, _) = read_all(&[64, 65, 64, 65, 64, 65, 64, 65]);
        assert_eq!(style, Style::Absolute);
    }

    #[test]
    fn a_settled_style_is_not_watched_any_more() {
        let mut style = Style::Absolute;
        let mut watch = Watch::default();
        assert_eq!(watch.read(&mut style, 65), (Move::To(65), false));
        assert_eq!(watch.read(&mut style, 65), (Move::To(65), false));
        assert_eq!(style, Style::Absolute);
    }
}
