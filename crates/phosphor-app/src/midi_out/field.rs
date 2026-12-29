//! The external-synth panel's rows: what each one shows, and how h/l move
//! it. The port is picked from a list (Enter), not stepped.

use super::{External, MAX_LATENCY_TENTHS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Port,
    Channel,
    BankMsb,
    BankLsb,
    Program,
    Latency,
}

impl Field {
    /// Top to bottom, as the panel draws them.
    pub const ALL: [Field; 6] = [Self::Port, Self::Channel, Self::BankMsb, Self::BankLsb, Self::Program, Self::Latency];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Port => "port",
            Self::Channel => "channel",
            Self::BankMsb => "bank msb",
            Self::BankLsb => "bank lsb",
            Self::Program => "program",
            Self::Latency => "latency",
        }
    }

    /// The row's value in the player's numbers.
    #[must_use]
    pub fn value(self, ext: &External) -> String {
        let seven = |v: Option<u8>| v.map_or_else(|| "none".to_string(), |v| v.to_string());
        match self {
            Self::Port => ext.port_label().to_string(),
            Self::Channel => (ext.channel + 1).to_string(),
            Self::BankMsb => seven(ext.bank_msb),
            Self::BankLsb => seven(ext.bank_lsb),
            Self::Program => ext.program.map_or_else(|| "none".to_string(), |p| (u16::from(p) + 1).to_string()),
            Self::Latency => latency_words(ext.latency_tenths),
        }
    }

    /// One press of h (down) or l (up); `big` for H and L. Answers whether
    /// anything changed.
    pub fn step(self, ext: &mut External, up: bool, big: bool) -> bool {
        let before = ext.clone();
        match self {
            Self::Port => {}
            Self::Channel => {
                let by = if big { 4 } else { 1 };
                ext.channel = if up { (ext.channel + by).min(15) } else { ext.channel.saturating_sub(by) };
            }
            Self::BankMsb => ext.bank_msb = step_seven(ext.bank_msb, up, big),
            Self::BankLsb => ext.bank_lsb = step_seven(ext.bank_lsb, up, big),
            Self::Program => ext.program = step_seven(ext.program, up, big),
            Self::Latency => {
                let by = if big { 10 } else { 1 };
                let next = if up { ext.latency_tenths + by } else { ext.latency_tenths - by };
                ext.latency_tenths = next.clamp(-MAX_LATENCY_TENTHS, MAX_LATENCY_TENTHS);
            }
        }
        *ext != before
    }
}

/// A 7-bit value that can also be unset: down from 0 is none, up from none
/// is 0, and it stops at 127.
fn step_seven(value: Option<u8>, up: bool, big: bool) -> Option<u8> {
    let by = if big { 10 } else { 1 };
    match (value, up) {
        (None, true) => Some(0),
        (None, false) => None,
        (Some(0), false) => None,
        (Some(v), false) => Some(v.saturating_sub(by)),
        (Some(v), true) => Some(v.saturating_add(by).min(127)),
    }
}

/// `+2.5 ms late`, `-1.0 ms early`, `0 ms`.
#[must_use]
pub fn latency_words(tenths: i16) -> String {
    let ms = f32::from(tenths) / 10.0;
    match tenths {
        0 => "0 ms".to_string(),
        t if t > 0 => format!("+{ms:.1} ms late"),
        _ => format!("{ms:.1} ms early"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_steps_from_none_through_its_range_and_back() {
        let mut ext = External::default();
        assert_eq!(Field::Program.value(&ext), "none");
        assert!(Field::Program.step(&mut ext, true, false));
        assert_eq!(Field::Program.value(&ext), "1");
        Field::Program.step(&mut ext, true, true);
        assert_eq!(ext.program, Some(10));
        for _ in 0..20 {
            Field::Program.step(&mut ext, true, true);
        }
        assert_eq!(Field::Program.value(&ext), "128");
        assert!(!Field::Program.step(&mut ext, true, false), "past the top changed something");
        ext.program = Some(0);
        Field::Program.step(&mut ext, false, false);
        assert_eq!(ext.program, None);
    }

    #[test]
    fn the_channel_and_latency_stop_at_their_ends() {
        let mut ext = External::default();
        assert!(!Field::Channel.step(&mut ext, false, false));
        for _ in 0..10 {
            Field::Channel.step(&mut ext, true, true);
        }
        assert_eq!(Field::Channel.value(&ext), "16");
        for _ in 0..200 {
            Field::Latency.step(&mut ext, true, true);
        }
        assert_eq!(ext.latency_tenths, MAX_LATENCY_TENTHS);
        assert_eq!(Field::Latency.value(&ext), "+100.0 ms late");
        ext.latency_tenths = -15;
        assert_eq!(Field::Latency.value(&ext), "-1.5 ms early");
    }
}
