//! A short line of text kept on the stack: what a frame drawn every 16 ms
//! writes a number or a name into — a readout, a note's name — instead of
//! a fresh `String` each time.
//!
//! Written through `std::fmt::Write`, so `write!` works as it does on a
//! `String`. A line longer than it holds is cut at the last whole
//! character that fits: a readout cut short, never a broken one.

use std::fmt;

/// Up to `N` bytes of text.
#[derive(Clone, Copy)]
pub(crate) struct Short<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Short<N> {
    #[must_use]
    pub(crate) const fn new() -> Self {
        Self { bytes: [0; N], len: 0 }
    }

    /// The text written so far.
    #[must_use]
    pub(crate) fn as_str(&self) -> &str {
        // Only whole characters are ever copied in, so this never fails.
        std::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }

    /// Start again, empty.
    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
}

impl<const N: usize> fmt::Write for Short<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            let w = c.len_utf8();
            if self.len + w > N {
                break;
            }
            c.encode_utf8(&mut self.bytes[self.len..self.len + w]);
            self.len += w;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write;

    /// It holds what is written, and cuts a long line at a whole character.
    #[test]
    fn holds_and_cuts_whole() {
        let mut s = Short::<8>::new();
        write!(s, "{:+.2}", 0.825).unwrap();
        assert_eq!(s.as_str(), "+0.82");
        s.clear();
        write!(s, "C#4 \u{2014} long").unwrap();
        assert_eq!(s.as_str(), "C#4 \u{2014} ");
    }
}
