//! An optional window for Phosphor: `phosphor --gui`.
//!
//! The terminal is Phosphor's screen, and this is not a second interface.
//! It is the terminal version itself — the same app, the same drawing, the
//! same keys — shown in a window of its own: a ratatui backend that draws
//! the cells with the GPU ([`host`]), and the window's keys, mouse, pastes
//! and dropped files turned into the events a terminal sends
//! ([`keys`], [`pointer`], [`shortcuts`]). What it adds is what a window
//! can do that a terminal cannot: crisp text at any size, blocks, braille
//! and box lines that tile with no seams, the right button always the
//! app's, and files dropped straight on it.
//!
//! Built only with the `gui` feature of `phosphor-studio`, so nothing of
//! winit or wgpu is in a build without it.

mod accessibility;
mod atlas;
mod bloom;
#[cfg(test)]
mod bloom_tests;
mod claims;
mod colour;
mod glow;
mod glyphs;
mod gpu;
mod grid;
mod host;
mod icon;
mod keys;
mod lines;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(test)]
mod offscreen_tests;
mod picture;
mod pointer;
mod prefs;
mod renderer;
mod scene;
mod session;
mod shell;
mod shortcuts;
mod sprites;

use anyhow::Result;
use phosphor_core::AudioRequest;

/// Whether the window's keys follow a Mac's: Option as Alt, Cmd as Super.
const MAC: bool = cfg!(target_os = "macos");

/// Open the window and run Phosphor in it until it is quit. The audio, the
/// MIDI and the mouse flags are the terminal version's own.
pub fn run(request: AudioRequest, enable_audio: bool, enable_midi: bool, enable_mouse: bool) -> Result<()> {
    let host = host::WindowHost::open()?;
    phosphor_tui::window::run_in(host, request, enable_audio, enable_midi, enable_mouse)
}

/// The window's title: the song's name, and whether it has unsaved
/// changes — on a Mac the dot in the close button says that, elsewhere a
/// star before the name, as other programs there do. A window that can no
/// longer draw says so there, the one place still shown, and what to do.
fn title(song: Option<&str>, changed: bool, broken: bool, mac: bool) -> String {
    let star = if changed && !mac { "*" } else { "" };
    let mut title = match song {
        Some(song) => format!("{star}Phosphor \u{2014} {song}"),
        None => format!("{star}Phosphor"),
    };
    if broken {
        title.push_str(" \u{2014} the window can't draw \u{b7} save and reopen");
    }
    title
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_song() {
        assert_eq!(title(Some("night drive"), false, false, true), "Phosphor \u{2014} night drive");
        assert_eq!(title(None, false, false, true), "Phosphor");
        assert_eq!(title(Some("night drive"), true, false, true), "Phosphor \u{2014} night drive", "the Mac's dot says it");
        assert_eq!(title(Some("night drive"), true, false, false), "*Phosphor \u{2014} night drive");
    }

    /// A window that stopped drawing says so, and how to keep the song.
    #[test]
    fn a_window_that_cannot_draw_says_so_in_its_title() {
        let t = title(Some("night drive"), true, true, false);
        assert!(t.starts_with("*Phosphor \u{2014} night drive"));
        assert!(t.ends_with("the window can't draw \u{b7} save and reopen"), "{t}");
    }
}
