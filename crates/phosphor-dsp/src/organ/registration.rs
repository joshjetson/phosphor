//! A registration as organists write and say it: `88 8000 000`, the nine
//! drawbars 16' to 1' grouped the way the bars are coloured — the two
//! brown sub-harmonics, the four foundation bars, the three upper
//! harmonics. The pedals' two bars are written `5 0`.
//!
//! One reader and one writer for every place a registration is text: the
//! factory bank (read at compile time, so a typo there is a build error),
//! the face's title, and a registration typed at the keys.

/// Why typed text is not a registration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationError {
    /// A character that is not a digit 0-8 or a space: a 9, most likely.
    NotADrawbar,
    /// Too few or too many digits for the set.
    Count { wanted: usize, got: usize },
}

impl RegistrationError {
    /// The error in the player's words.
    #[must_use]
    pub fn message(self) -> String {
        match self {
            Self::NotADrawbar => "drawbars go 0 to 8".to_string(),
            Self::Count { wanted, got } => format!("{wanted} drawbars to this set \u{00b7} {got} typed"),
        }
    }
}

/// `text` as `N` drawbar positions: digits 0-8, spaces anywhere.
pub const fn parse<const N: usize>(text: &str) -> Result<[u8; N], RegistrationError> {
    let bytes = text.as_bytes();
    let mut out = [0; N];
    let (mut i, mut n) = (0, 0);
    while i < bytes.len() {
        let b = bytes[i];
        if b != b' ' {
            if b < b'0' || b > b'8' {
                return Err(RegistrationError::NotADrawbar);
            }
            if n < N {
                out[n] = b - b'0';
            }
            n += 1;
        }
        i += 1;
    }
    if n == N {
        Ok(out)
    } else {
        Err(RegistrationError::Count { wanted: N, got: n })
    }
}

/// Drawbar positions as text: nine grouped `88 8000 000`, two as `5 0`.
/// A bar part way reads as the position it is nearest.
#[must_use]
pub fn text(positions: &[f64]) -> String {
    let digit = |p: f64| char::from(b'0' + p.round().clamp(0.0, 8.0) as u8);
    let mut out = String::with_capacity(11);
    for (i, &p) in positions.iter().enumerate() {
        if (positions.len() == 9 && (i == 2 || i == 6)) || (positions.len() == 2 && i == 1) {
            out.push(' ');
        }
        out.push(digit(p));
    }
    out
}
