//! Terminal UI frontend for Phosphor.

pub mod actions;
mod app;
mod console;
pub mod debug_log;
mod deck_out;
mod hangup;
mod midi_in;
pub mod pixels;
pub mod session;
mod splash;
pub mod state;
mod typing_layout;
pub mod window;
#[cfg(test)]
mod test_pixels;
#[cfg(test)]
mod test_pixels_scenes;
#[cfg(test)]
mod test_pixels_faces;
#[cfg(test)]
mod test_pixels_glow;
#[cfg(test)]
mod test_pixels_devices;
#[cfg(test)]
mod test_pixels_roll_motion;
#[cfg(test)]
mod test_window;
#[cfg(test)]
mod test_add_browser;
#[cfg(test)]
mod test_fx_browser;
#[cfg(test)]
mod test_fx_presets;
#[cfg(test)]
mod test_harness;
#[cfg(test)]
mod test_player_folder;
#[cfg(test)]
mod test_freeze;
#[cfg(test)]
mod test_freeze_keys;
#[cfg(test)]
mod test_select_rows;
#[cfg(test)]
mod test_small_ux;
#[cfg(test)]
mod test_hardware_strip;
#[cfg(test)]
mod test_unfreeze_replay;
#[cfg(test)]
mod test_bounce;
#[cfg(test)]
mod test_euclid;
#[cfg(test)]
mod test_groups;
#[cfg(test)]
mod test_audio_devices;
mod test_audio_tracks;
mod test_computer_audio;
#[cfg(test)]
mod test_audio_import;
#[cfg(test)]
mod test_fades;
#[cfg(test)]
mod test_comping;
#[cfg(test)]
mod test_comping_song;
#[cfg(test)]
mod test_chords;
#[cfg(test)]
mod test_clip_link;
mod test_pattern_clips;
mod test_clip_loop;
#[cfg(test)]
mod test_clips;
#[cfg(test)]
mod test_poly_pressure;
#[cfg(test)]
mod test_note_tools;
#[cfg(test)]
mod test_note_tools_song;
#[cfg(test)]
mod test_fader;
#[cfg(test)]
mod test_engine_build;
#[cfg(test)]
mod test_export;
#[cfg(test)]
mod test_midi_files;
#[cfg(test)]
mod test_fx;
#[cfg(test)]
mod test_sends;
#[cfg(test)]
mod test_master;
#[cfg(test)]
mod test_mixer;
#[cfg(test)]
mod test_fx_comp;
#[cfg(test)]
mod test_fx_delay;
#[cfg(test)]
mod test_fx_eq;
#[cfg(test)]
mod test_fx_reverb;
#[cfg(test)]
mod test_fx_tape;
#[cfg(test)]
mod test_fx_limiter;
mod test_fx_pitch;
mod test_everyday_fx_song;
mod test_fx_filter;
mod test_fx_gate;
mod test_tune_played;
mod test_pitch_edit;
mod test_pitch_song;
mod test_fx_saturator;
mod test_fx_time;
mod test_fx_utility;
#[cfg(test)]
mod test_fx_vintage;
#[cfg(test)]
mod test_vocoder;
#[cfg(test)]
mod test_vocoder_song;
#[cfg(test)]
mod test_keys;
#[cfg(test)]
mod test_kits;
#[cfg(test)]
mod test_wavetable;
mod test_wavetable_curve;
mod test_wavetable_mod;
mod test_wavetable_table_edit;
mod test_wavetable_tables;
#[cfg(test)]
mod test_kit_rows;
#[cfg(test)]
mod test_midi_fx;
#[cfg(test)]
mod test_chordulator;
#[cfg(test)]
mod test_tonnetz;
#[cfg(test)]
mod test_wingman;
#[cfg(test)]
mod test_lfo;
#[cfg(test)]
mod test_automation_lanes;
#[cfg(test)]
mod test_automation_record;
#[cfg(test)]
mod test_midi_learn;
mod test_midi_out;
#[cfg(test)]
mod test_midi_sync;
#[cfg(test)]
mod test_plugins;
#[cfg(test)]
mod test_practice;
#[cfg(test)]
mod test_playground;
#[cfg(test)]
mod test_playground_canvas;
#[cfg(test)]
mod test_playground_set;
#[cfg(test)]
mod test_loop_fx;
#[cfg(test)]
mod test_ruler;
#[cfg(test)]
mod test_section;
#[cfg(test)]
mod test_join;
#[cfg(test)]
mod test_join_audio;
#[cfg(test)]
mod test_loop_line;
#[cfg(test)]
mod test_ruler_clicks;
#[cfg(test)]
mod test_song_key;
#[cfg(test)]
mod test_standard_keys;
#[cfg(test)]
mod test_main_screen;
#[cfg(test)]
mod test_sections;
#[cfg(test)]
mod test_ruler_sense;
#[cfg(test)]
mod test_faces;
mod test_organ_face;
#[cfg(test)]
mod test_cs80_face;
#[cfg(test)]
mod test_panels;
#[cfg(test)]
mod test_presets;
#[cfg(test)]
mod test_favourites;
#[cfg(test)]
mod test_dream;
#[cfg(test)]
mod test_dream_layers;
#[cfg(test)]
mod test_library;
#[cfg(test)]
mod test_sequencer;
#[cfg(test)]
mod test_automation;
#[cfg(test)]
mod test_recording;
#[cfg(test)]
mod test_count_in;
#[cfg(test)]
mod test_record_ghosts;
#[cfg(test)]
mod test_note_resize;
#[cfg(test)]
mod test_capture;
#[cfg(test)]
mod test_computer_keys;
#[cfg(test)]
mod test_live_routing;
#[cfg(test)]
mod test_auto_chop;
#[cfg(test)]
mod test_chop;
#[cfg(test)]
mod test_chop_card;
#[cfg(test)]
mod deck_sim;
#[cfg(test)]
mod test_deck_coverage;
#[cfg(test)]
mod test_deck_journeys;
#[cfg(test)]
mod test_sampler;
#[cfg(test)]
mod test_sampler_clipboard;
#[cfg(test)]
mod test_sidechain;
#[cfg(test)]
mod test_stretch;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod test_history;
#[cfg(test)]
mod test_session;
#[cfg(test)]
mod test_undo;
#[cfg(test)]
mod test_motion;
#[cfg(test)]
mod test_mouse;
#[cfg(test)]
mod test_roll_nav;
#[cfg(test)]
mod test_mouse_controls;
#[cfg(test)]
mod test_eq_bands;
#[cfg(test)]
mod test_picture_handles;
#[cfg(test)]
mod test_fx_handles;
#[cfg(test)]
mod test_menu_keys;
#[cfg(test)]
mod test_frozen_handles;
#[cfg(test)]
mod test_modal_rows;
#[cfg(test)]
mod test_more_handles;
#[cfg(test)]
mod test_more_rows;
#[cfg(test)]
mod test_lane_drags;
#[cfg(test)]
mod test_editor_drags;
#[cfg(test)]
mod test_analyser;
#[cfg(test)]
mod test_program_banks;
#[cfg(test)]
mod test_mouse_edit;
#[cfg(test)]
mod test_clip_drag;
#[cfg(test)]
mod test_clip_drag_tracks;
#[cfg(test)]
mod test_clip_editing;
#[cfg(test)]
mod test_clip_select;
#[cfg(test)]
mod test_clip_snap;
#[cfg(test)]
mod test_context_menu;
#[cfg(test)]
mod test_right_click;
#[cfg(test)]
mod test_sgr;
#[cfg(test)]
mod test_lane_grid;
#[cfg(test)]
mod test_mouse_modes;
#[cfg(test)]
mod test_mouse_gestures;
#[cfg(test)]
mod test_mouse_sweep;
#[cfg(test)]
mod test_razor;
#[cfg(test)]
mod test_click_a_beat;
#[cfg(test)]
mod test_velocity_lane;
#[cfg(test)]
mod test_arrows;
#[cfg(test)]
mod test_update;
#[cfg(test)]
mod test_versions;
#[cfg(test)]
mod test_whats_new;
mod theme;
mod ui;
mod update;

use anyhow::Result;
use phosphor_core::AudioRequest;

/// Run the TUI application.
///
/// `request` is what the command line asked for, which is usually nothing at
/// all — see [`AudioRequest`]. What the engine ends up running at is decided
/// by the device, inside [`app::App::new`].
///
/// `enable_mouse` false keeps the mouse off for this run whatever the
/// preference says (`--no-mouse`).
pub fn run(request: AudioRequest, enable_audio: bool, enable_midi: bool, enable_mouse: bool) -> Result<()> {
    let hangup = prepare();
    // Asked while standard output is still the terminal.
    console::ask_key_releases();
    // From here until the run ends, what plugins print goes to the log,
    // not over the screen. Taken before anything can load one.
    let _console = console::take();
    let app = app::App::new_with_splash(request, enable_audio, enable_midi)?;
    start(app, hangup, enable_mouse).run()
}

/// What every launch does before the screen is taken, in the terminal or
/// in a window: the log, the clock, the theme, the panic message's way
/// out, and the watch for a hangup.
fn prepare() -> hangup::Hangup {
    debug_log::init();
    // Pin the MIDI arrival clock before any audio or MIDI thread exists, so
    // reads on the audio thread never race a first-call initialisation.
    phosphor_midi::clock::init();
    theme::load_preference();

    // Install panic handler that logs to our debug file before crashing
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        let bt = std::backtrace::Backtrace::force_capture();
        debug_log::log("PANIC", &format!("{msg} at {location}"));
        debug_log::log("PANIC", &format!("backtrace:\n{bt}"));
        // The message is for the terminal, not for the log plugins print to,
        // and the terminal is handed back first, even from the splash.
        console::leave();
        default_hook(info);
    }));

    // Listening for a hangup or a terminate before the screen is taken: a
    // signal during the splash or the seconds of start-up would otherwise
    // end the process with the terminal left in raw mode on the alternate
    // screen. One that arrives then is acted on as soon as the run starts.
    let hangup = hangup::Hangup::default();
    hangup.watch();
    hangup
}

/// The app just built, made ready for a real launch: what only a real
/// launch may start, and the preferences only it reads.
fn start(mut app: app::App, hangup: hangup::Hangup, enable_mouse: bool) -> app::App {
    app.hangup = hangup;
    // Both notices are wired here, in the real launch, and never in `App::new`:
    // the card reads the last-seen file and the update check spawns a thread and
    // reaches the network — none of which a headless test may do. A test builds
    // its app through `App::new`, so it never meets either. The first-run tour
    // is the same, and on that first launch it takes the card's place.
    if !app.start_tour_on_first_launch() {
        app.show_whats_new_on_startup();
    }
    app.start_update_check();
    // The same rule for plugins: the scan loads other people's code (in
    // child processes) and walks system folders, and the crash note and the
    // recent list are files in Phosphor's folder — only a real launch.
    app.start_plugins();
    app.start_mouse(enable_mouse);
    // Motion is a preference of this computer, read only here: every test
    // draws with it off, the screen as it always was. A window keeps its
    // own, full unless the player chose otherwise there.
    app.nav.motion.level =
        if crate::pixels::on() { phosphor_app::motion::Level::load_window(crate::window::reduce_motion()) } else { phosphor_app::motion::Level::load() };
    // So is the automation write mode, touch or latch.
    app.nav.automation.record.mode = phosphor_app::envelope::record::Mode::load();
    app
}
