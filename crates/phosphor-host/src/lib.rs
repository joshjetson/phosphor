//! Hosting other people's plugins: CLAP and VST3.
//!
//! Everything here touches a dynamic library someone else wrote, so it is
//! kept apart from the rest of Phosphor — the only crate with `unsafe` FFI
//! into third-party code, and nothing in it knows about tracks, sessions or
//! the screen. What it offers is mechanics: where plugins live on this
//! computer ([`discover`]), what is in each one, found without trusting it
//! ([`scan`]).

pub mod discover;
pub mod scan;

use serde::{Deserialize, Serialize};

/// Which plugin standard a plugin is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Clap,
    Vst3,
}

impl Format {
    pub const ALL: [Self; 2] = [Self::Clap, Self::Vst3];

    /// What the menus call it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Clap => "CLAP",
            Self::Vst3 => "VST3",
        }
    }

    /// The word it is stored under, and the one `--scan-plugin --format`
    /// takes: `clap`, `vst3`.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Clap => "clap",
            Self::Vst3 => "vst3",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The file extension a plugin of this format carries.
    #[must_use]
    pub fn extension(self) -> &'static str {
        self.key()
    }
}
