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

mod atlas;
mod colour;
mod glyphs;
mod gpu;
mod grid;
mod host;
mod keys;
mod lines;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(test)]
mod offscreen_tests;
mod pointer;
mod prefs;
mod renderer;
mod scene;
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
/// star before the name, as other programs there do.
fn title(song: Option<&str>, changed: bool, mac: bool) -> String {
    let star = if changed && !mac { "*" } else { "" };
    match song {
        Some(song) => format!("{star}Phosphor \u{2014} {song}"),
        None => format!("{star}Phosphor"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_names_the_song() {
        assert_eq!(title(Some("night drive"), false, true), "Phosphor \u{2014} night drive");
        assert_eq!(title(None, false, true), "Phosphor");
        assert_eq!(title(Some("night drive"), true, true), "Phosphor \u{2014} night drive", "the Mac's dot says it");
        assert_eq!(title(Some("night drive"), true, false), "*Phosphor \u{2014} night drive");
    }
}
