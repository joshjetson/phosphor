//! Shared business logic for Phosphor DAW frontends.
//!
//! This crate contains the application state, data models, navigation logic,
//! undo/redo system, session serialization, and all types needed by both
//! the TUI and GUI frontends. It has no dependency on any rendering framework.

pub mod actions;
pub mod analyser;
pub mod audio_file;
pub mod audio_track;
pub mod benchmark;
pub mod bounce;
pub mod busy_song;
pub mod capture;
pub mod chance;
pub mod chords;
pub mod comp_print;
pub mod computer_keys;
pub mod config;
pub mod device;
pub mod discrete;
pub mod dream;
pub mod engine_build;
pub mod envelope;
pub mod export;
pub mod factory;
pub mod favourites;
pub mod format;
pub mod freeze;
pub mod fx;
pub mod instrument;
pub mod kits;
pub mod lfo;
pub mod master_meter;
pub mod midi_file;
pub mod midi_learn;
pub mod midi_out;
pub mod midi_sync;
pub mod motion;
pub mod note_tools;
pub mod param_names;
pub mod paths;
pub mod player_file;
pub mod playground;
pub mod plugins;
pub mod preset;
pub mod process;
pub mod practice;
pub mod program_bank;
pub mod progressions;
pub mod render;
pub mod retune;
pub mod pattern_clip;
pub mod right_click;
pub mod sampler;
pub mod sends;
pub mod sequencer;
pub mod session;
pub mod sidechain;
pub mod session_load;
pub mod song_tools;
pub mod sound_ref;
pub mod sound_search;
pub mod state;
pub mod stretch;
pub mod surface;
pub mod timeline;
pub mod tour;
pub mod version;
pub mod versions;
pub mod wall_clock;
pub mod wavetable;
pub mod whats_new;
pub mod wingman;
#[cfg(test)]
mod write_policy;

/// The one way a file of the player's is written: whole or not at all.
pub use phosphor_core::safe_file;
