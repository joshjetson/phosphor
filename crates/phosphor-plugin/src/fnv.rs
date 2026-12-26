//! FNV-1a, the 64-bit hash every value Phosphor writes into a file is
//! fingerprinted with: a preset's panel layout, a wavetable's content.
//!
//! Not `DefaultHasher`, whose algorithm the standard library reserves the
//! right to change — these values are stored, so they must come out the
//! same on every build and machine. One copy, so two fingerprints of the
//! same bytes can never disagree.

/// A running FNV-1a hash.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1a(u64);

impl Fnv1a {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    #[must_use]
    pub const fn new() -> Self {
        Self(Self::OFFSET)
    }

    /// Take in `bytes`, in order.
    pub fn eat(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(Self::PRIME);
        }
    }

    #[must_use]
    pub const fn finish(self) -> u64 {
        self.0
    }
}

impl Default for Fnv1a {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published test vectors for 64-bit FNV-1a.
    #[test]
    fn matches_the_published_vectors() {
        let hash = |text: &str| {
            let mut h = Fnv1a::new();
            h.eat(text.as_bytes());
            h.finish()
        };
        assert_eq!(hash(""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash("a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(hash("foobar"), 0x8594_4171_f739_67e8);
    }
}
