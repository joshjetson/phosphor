//! TUI application — wires up audio engine, MIDI input, and the terminal UI.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use phosphor_core::cpal_backend::{CpalBackend, StreamFormat};
use phosphor_core::engine::{Engine, EngineAudio};
use phosphor_core::silent_clock::{EngineDrive, SilentClock};
use phosphor_core::fx::GrMeter;
use phosphor_core::mixer::{Mixer, MixerCommand, clip_snapshot_channel, mixer_command_channel};
use phosphor_core::transport::Transport;
use phosphor_core::project::{TrackHandle, TrackKind};
use phosphor_core::{AudioRequest, EngineConfig};
use phosphor_midi::ring::midi_ring_buffer;
use phosphor_app::engine_build;
use phosphor_app::audio_track::devices::{Chosen, Side};

use standard_keys::Cut;
use crate::state::{self, ClipTab, ClipViewFocus, ConfirmKind, FxPanelTab, InputModalKind, InstrumentType, NavState, Pane, PianoRollFocus, SpaceAction, TransportElement};
mod add_browser_keys;
mod add_track;
mod analyser;
mod arrows;
pub(crate) mod audio_chop;
pub(crate) mod auto_chop;
mod chop_land;
pub(crate) mod chop_listen;
mod audio_clip_ops;
pub(crate) mod audio_import;
mod audio_devices;
mod audio_setup;
mod capture;
mod chords;
pub(crate) mod computer_audio;
mod clip_clipboard;
mod clip_join;
mod clip_link;
mod clip_loop;
mod clip_place;
pub(crate) mod clip_ride;
mod clip_select;
mod clip_snap;
pub(crate) mod context_menu;
mod program_menu;
mod ruler_menu;
mod computer_keys;
mod control_value;
mod cs80_keys;
mod delete;
mod device_keys;
mod wavetable_mod_keys;
pub(crate) mod wavetable_tables;
mod drain;
mod edit_mode;
mod envelope_keys;
mod envelope_picker;
mod envelopes;
mod mouse_envelope;
mod export;
mod fades;
mod frame;
mod favourites;
mod library;
mod mouse_fades;
mod file_picker;
mod freeze;
mod bounce;
mod groups;
mod history;
mod keys;
mod kits;
mod lane_keys;
mod limiter_aim;
mod mouse_pitch;
mod pitch_card;
mod pitch_edit;
mod pitch_keys;
mod fx_browser_keys;
mod fx_clipboard;
mod fx_presets;
mod fx_keys;
mod lfo_ops;
mod master;
mod midi_files;
mod midi_learn;
mod midi_learn_apply;
pub(crate) mod midi_out;
mod midi_sync;
mod dream_keys;
mod dream_layers;
mod dream_library_ops;
mod dream_live;
mod dream_midi;
mod dream_ops;
mod dream_rack;
mod dream_stars;
mod external_keys;
mod mixer_keys;
mod mixer_ops;
mod motion;
mod mouse;
mod mouse_band;
mod mouse_clip_carry;
mod mouse_controls;
mod mouse_cs80;
mod mouse_curve;
mod mouse_table;
pub(crate) mod mouse_drag;
pub(crate) mod mouse_handles;
mod mouse_keys;
mod panel_menu;
mod mouse_lanes;
mod mouse_lists;
mod mouse_mixer;
mod mouse_modes;
mod mouse_organ;
mod mouse_roll;
pub(crate) mod roll_nav;
mod mouse_steps;
mod mouse_wave;
mod mouse_zones;
mod organ_keys;
mod pace;
mod pace_signs;
mod panel_clip;
mod pattern_ops;
mod razor;
mod returns;
mod routing;
mod ruler_mouse;
mod sends_block;
mod strip_keys;
mod sequencer_bounce;
pub(crate) mod sequencer_keys;
mod sequencer_record;
mod piano_roll;
mod note_tools;
mod roll_lane;
mod velocity;
mod mouse_roll_lane;
pub(crate) mod plugin_ops;
mod plugin_panel_keys;
mod presets;
mod session_io;
mod side_picker;
mod song_key;
mod space_search_keys;
pub(crate) mod standard_keys;
mod stretch_ops;
mod clips;
mod deck;
mod deck_bank;
mod deck_function;
mod deck_lights;
mod deck_tracks;
mod midi_fx_ops;
mod tonnetz_keys;
mod vocoder_setup;
mod practice_ops;
mod mouse_playground;
mod playground_canvas;
mod playground_keys;
mod playground_ops;
mod playground_set;
mod loop_fx;
mod sampler_chop;
mod sampler_clipboard;
mod sampler_keys;
mod sampler_ops;
mod sampler_source;
mod sampler_trim;
mod sampler_zones;
mod section_ops;
mod sections;
mod sound_watch;
mod take_print;
mod takes;
mod tempo;
mod tracks;
mod inserts;
mod transport;
mod undo_redo;
mod update_ops;
mod versions;
mod wavetables;
mod whats_new;
mod tour;
mod wingman;
use arrows::{capital, Arrows};

/// Shared MIDI status for the UI to display.
pub struct MidiStatus {
    /// Last received note (for display).
    pub last_note: AtomicU8,
    /// Whether any MIDI port is connected.
    pub connected: AtomicBool,
    /// Number of messages received (wraps).
    pub message_count: std::sync::atomic::AtomicU32,
}

impl MidiStatus {
    pub fn new() -> Self {
        Self {
            last_note: AtomicU8::new(0),
            connected: AtomicBool::new(false),
            message_count: std::sync::atomic::AtomicU32::new(0),
        }
    }
}

pub struct App {
    pub(crate) engine: Arc<Engine>,
    pub(crate) nav: NavState,
    pub(crate) running: bool,
    _audio_backend: Option<CpalBackend>,
    /// What keeps time when no device does — see
    /// [`phosphor_core::silent_clock`]. Declared after the device so the
    /// stream is closed before the clock thread is stopped and joined.
    sound: sound_watch::SoundWatch,
    /// The interface's input stream, once something has opened it — see
    /// `audio_setup`. Held so it keeps running.
    pub(crate) audio_input: Option<phosphor_core::cpal_input::CpalInput>,
    /// Where an opened input is handed to the audio callback. `None` with
    /// no audio device, which is every test.
    pub(crate) input_handoff: Option<crossbeam_channel::Sender<phosphor_core::audio_input::InputReceiver>>,
    /// Where the setup card's device lists come from: the system's, or —
    /// with no audio, and in every test — a list of its own.
    pub(crate) devices: Box<dyn phosphor_core::devices::AudioDevices>,
    /// Where the computer's own sound comes from: the system's, or — with
    /// no audio, and in every test — one that has none, or a made-up one.
    /// See `computer_audio`.
    pub(crate) computer_audio: Box<dyn phosphor_core::computer_audio::ComputerAudio>,
    /// Where a capture of the computer's sound is handed to the audio
    /// callback. `None` with no audio device, which is every test.
    pub(crate) computer_handoff: Option<crossbeam_channel::Sender<phosphor_core::audio_input::InputReceiver>>,
    /// The capture running, held so it keeps running.
    pub(crate) computer_capture: Option<computer_audio::ComputerCapture>,
    /// When an app that was not open is looked for again.
    pub(crate) computer_retry: Option<std::time::Instant>,
    /// A take of the computer under way: since when, and whether anything
    /// has been heard.
    pub(crate) computer_quiet: Option<(std::time::Instant, bool)>,
    /// An armed track's input that Enter left on `sys`, and since when:
    /// the capture starts once it has rested there a moment, not as the
    /// cycle passes through.
    pub(crate) computer_rest: Option<(usize, std::time::Instant)>,
    /// Whether the player has said yes, on this computer, to the question
    /// asked before the first capture on a Mac.
    pub(crate) computer_agreed: bool,
    /// The sampler `C` on an audio clip made for its chop, while the chop
    /// is open on it. See `audio_chop`.
    pub(crate) chop_bridge: Option<audio_chop::ChopBridge>,
    /// A long recording's band being read for the chop screen. See
    /// `chop_listen`.
    pub(crate) chop_listening: Option<chop_listen::ChopListen>,
    /// A clip of notes being played through its instrument for a chop.
    /// See `auto_chop`.
    pub(crate) note_render: Option<auto_chop::NoteRender>,
    /// The engine as its drivers see it, for a newly chosen output to
    /// drive. `None` only in a test app, which drives nothing.
    drive: Option<Arc<EngineDrive>>,
    /// What the command line asked of the output, asked again of a newly
    /// chosen one.
    request: AudioRequest,
    /// The longest block the engine's buffers were made for.
    max_buffer_frames: usize,
    /// The device a "use it for both?" is about, while it is asked.
    pub(crate) pending_both: Option<String>,
    /// The writer that turns audio tracks' recordings into takes — see
    /// [`phosphor_app::audio_track::recorder`]. `None` with no audio device.
    pub(crate) recorder: Option<phosphor_app::audio_track::recorder::Recorder>,
    _midi_status: Arc<MidiStatus>,
    /// Every MIDI input, opened as it appears. `None` when MIDI is off.
    midi_inputs: Option<crate::midi_in::MidiInputs>,
    /// What following a MIDI clock remembers between frames: see
    /// [`midi_sync`].
    sync: midi_sync::SyncMemory,
    /// The engine's MIDI ring, for the computer keyboard's notes: the door
    /// a controller's notes go through, there with no port open.
    keys_ring: Arc<std::sync::Mutex<phosphor_midi::ring::MidiRingSender>>,
    /// Tests play a keyboard through `handle_tap_event` with no port open:
    /// this stands in for one, so learning from the keys can be driven.
    #[cfg(test)]
    pub(crate) midi_keyboard_stand_in: bool,
    /// Every message the live door sent, for tests of what the mouse plays
    /// (the ribbon's bends, a face key's pressure).
    #[cfg(test)]
    pub(crate) live_sent: Vec<[u8; 3]>,
    /// The deck's lights, when there is MIDI at all. `None` when MIDI is off.
    pub(crate) deck_out: Option<crate::deck_out::DeckOut>,
    /// MIDI out to external synths and the clock: the ports and what was
    /// last sent. `None` without MIDI. See [`midi_out`].
    pub(crate) midi_out: Option<midi_out::MidiOut>,
    next_track_id: usize,
    /// Recorded passes from the engine, committed as they are received.
    clip_rx: phosphor_core::mixer::Takes,
    /// What the engine's tracks are built to: every track is built here,
    /// on this thread, and sent ready (see `send_built`).
    track_shape: phosphor_core::mixer::TrackShape,
    /// The slots, by their strip's mixer id and their place in its chain,
    /// whose sidechain names a pad that has gone — said once, when it
    /// goes. See `App::watch_pad_keys`.
    pads_gone: Vec<(usize, usize)>,
    /// Last saved/loaded file path for Ctrl+S quick save.
    pub(crate) session_path: Option<std::path::PathBuf>,
    /// The name a song with no file yet goes by — the MIDI file it was
    /// opened from — offered by the save list and the export. Cleared by
    /// any load and by the first save.
    pub(crate) untitled_stem: Option<String>,
    /// The song the unsaved-changes question is about to open.
    pub(crate) pending_open: Option<String>,
    /// When saved versions of the song are kept, and the one being written.
    /// Off until the real launch turns it on — see `versions`.
    pub(crate) versions: phosphor_app::versions::Keeper,
    /// The saved version a question is about to go back to.
    pub(crate) pending_version: Option<std::path::PathBuf>,
    /// A hangup or a terminate: keep the changes as a version, then leave.
    /// Listened for only by the real launch — see `crate::hangup`.
    pub(crate) hangup: crate::hangup::Hangup,
    /// Where user preset banks are kept — `~/.phosphor/presets` on Unix,
    /// `%APPDATA%\phosphor\presets` on Windows, or `None` when the
    /// environment names no home directory at all. A field rather than a call
    /// so the tests can point it at a scratch directory instead of the
    /// player's own presets.
    pub(crate) preset_dir: Option<std::path::PathBuf>,
    /// Where the player's own drum kits are kept — `<app dir>/kits`. A field
    /// for the reason `preset_dir` is one.
    pub(crate) kits_dir: Option<std::path::PathBuf>,
    /// The user kit each Drum Rack's engine was last handed, by mixer id —
    /// what the reconcile pass compares a track's kit against. See `kits`.
    pub(crate) kits_in_engine: std::collections::HashMap<usize, Arc<phosphor_app::kits::UserKit>>,
    /// Kits the engine was told to stop playing, held a little longer. The
    /// audio thread drops its copies of their sounds when it gets round to
    /// the command, and that drop must never be the last one — a free on
    /// the real-time thread. The sampler's undo steps play this part for
    /// its pads; a kit replaced by saving a new version of it has nothing
    /// else holding it.
    pub(crate) retired_kits: Vec<Arc<phosphor_app::kits::UserKit>>,
    /// Every recording the engine has been handed, held until nothing else
    /// does — see [`phosphor_app::audio_track::pins`].
    pub(crate) audio_pins: phosphor_app::audio_track::pins::Pins,
    /// Where the file picker opens: the projects folder and the samples
    /// folder, or `None` for "ask `phosphor_app::paths`", which is where
    /// every running copy starts.
    ///
    /// Also where it was *last*: the picker writes the folder it walked to
    /// back here, so the next one opens on it — Save As after an Open starts
    /// where the player just was rather than back at the top. Two of them
    /// rather than one, because projects and samples are different places
    /// and neither should follow the other.
    ///
    /// Fields for the reason `preset_dir` is one — a test points them at a
    /// scratch directory rather than listing, and creating folders in, the
    /// home directory of whoever happens to be running the suite. Resolved
    /// when the picker opens rather than at startup, because resolving one
    /// makes it.
    pub(crate) browse_sessions: Option<std::path::PathBuf>,
    pub(crate) browse_samples: Option<std::path::PathBuf>,
    /// Where the import picker was last, apart from the songs': a sound
    /// fetched from a sounds folder must not make the next save of a new
    /// song land among the sounds. `None` until an import walks somewhere,
    /// and the import starts where the songs are.
    pub(crate) browse_imports: Option<std::path::PathBuf>,
    /// A wavetable import under way: which oscillator, and a file waiting
    /// for its frame size. See `wavetable_tables`.
    pub(crate) table_import: wavetable_tables::TableImport,
    /// An audio file being imported, and where it was asked for. See
    /// `audio_import`.
    pub(crate) audio_import: audio_import::AudioImport,
    /// The terminal's width at the last layout: what a message long enough
    /// to need shortening is shortened to.
    pub(crate) screen_w: u16,
    /// The file the save picker is waiting for a yes about.
    ///
    /// Held here rather than re-derived when the answer comes back: the
    /// question names a file on the screen, and the write has to be the file
    /// that was named — not whatever the picker's name line says a moment
    /// later.
    pub(crate) pending_save: Option<std::path::PathBuf>,
    /// The new vocoder the voice question is about, while it is up. See
    /// `vocoder_setup`.
    pub(crate) voice_offer: Option<vocoder_setup::VoiceOffer>,
    /// The export rendering on its own thread, while one is. See `export`.
    pub(crate) export_job: Option<export::ExportJob>,
    /// The plugin scan running on its own thread, while one is, and whether
    /// the player asked for it (and so is owed the result). See
    /// `plugin_ops`.
    pub(crate) plugin_scan: Option<(phosphor_app::plugins::scan::Scanning, bool)>,
    /// The plugin that crashed the last run, while the questions about it
    /// are on the screen, and whether it may still be asked about (a second
    /// crash skips it instead).
    pub(crate) crashed_plugin: Option<(phosphor_app::plugins::crash::Loading, bool)>,
    /// A plugin about to load, waiting one frame so "loading …" is on the
    /// screen while it does. See `plugin_ops::PluginWait`.
    pub(crate) plugin_wait: Option<plugin_ops::PluginWait>,
    /// Instruments and effects the mix is done with, sent back from the
    /// audio thread to be dropped here. `None` with no audio device.
    retired: Option<crossbeam_channel::Receiver<phosphor_core::mixer::Retired>>,
    /// How late each path of the mix was when the engine was last sent delay
    /// compensation for it. See `sync_compensation`.
    pub(crate) compensated: phosphor_core::mixer::Latencies,
    /// The meter of the limiter or gate whose panel may be listening in (a
    /// limiter's also watching its loudness), so it can be let go of when
    /// the panel goes. See `fx_keys::limiter`.
    pub(crate) listen_watch: Option<std::sync::Arc<phosphor_core::fx::GrMeter>>,
    /// The master limiter's aim, while it renders, and its result while it
    /// waits on a question. See `limiter_aim`.
    pub(crate) aim_job: Option<limiter_aim::AimJob>,
    pub(crate) aim_pending: Option<limiter_aim::PendingAim>,
    /// The take the `-- PITCH --` view is listening to, while it does. See
    /// `pitch_edit`.
    pub(crate) pitch_listen: Option<phosphor_app::retune::analyses::Listening>,
    /// The loops' tempo renders: made on a thread of their own, kept for
    /// the sounds that play them. See `stretch_ops`.
    pub(crate) stretch: phosphor_app::stretch::Renders,
    /// Whose tempo the open "bpm" field is for. See `stretch_ops`.
    pub(crate) loop_tempo_for: Option<stretch_ops::TempoField>,
    /// A track freezing on its own thread, while one is. See `freeze`.
    pub(crate) freeze_job: Option<freeze::FreezeJob>,
    /// A track bouncing on its own thread, while one is. See `bounce`.
    pub(crate) bounce_job: Option<bounce::BounceJob>,
    /// A comp printing on its own thread, while one is. See `take_print`.
    pub(crate) print_job: Option<take_print::PrintJob>,
    /// The tracks, by mixer id, the engine is playing frozen audio for.
    pub(crate) engine_frozen: engine_build::FrozenHeld,
    /// The song's edit id when frozen tracks' keys were last looked at:
    /// an edit anywhere may have changed what one of them keys off.
    pub(crate) frozen_keys_seen: u64,
    /// The key being handled, while it is: what a question it raises can
    /// play again once answered.
    pub(crate) key_in_hand: Option<crossterm::event::KeyEvent>,
    /// The key whose edit asked to unfreeze its track: a yes unfreezes and
    /// then makes the edit, so the key pressed is not lost.
    pub(crate) unfreeze_replay: Option<crossterm::event::KeyEvent>,
    /// The track "unfreeze it to edit?" is about, by mixer id: not always
    /// the cursor's, and the cursor is left where the player has it.
    pub(crate) unfreeze_asked: Option<usize>,
    /// A pattern typed onto a clip of notes, waiting for the yes that lets
    /// it replace them.
    pub(crate) pattern_ask: Option<pattern_ops::PatternAsk>,
    /// A pattern waiting for its bar line while the old one plays — see
    /// `pattern_ops`.
    pub(crate) pattern_landing: Option<pattern_ops::PatternLanding>,
    /// Where exports go: the folder last chosen in the export picker, or
    /// `None` for `config.json`'s, then the music folder. A field for the
    /// reason `preset_dir` is one — under test it is a scratch folder, so no
    /// suite run writes into a player's music.
    pub(crate) export_dir: Option<std::path::PathBuf>,
    /// The playground's set, recorded while it plays — see
    /// [`phosphor_app::playground::record`].
    pub(crate) set_recorder: phosphor_app::playground::record::SetRecorder,
    /// Status message shown briefly at bottom of screen.
    pub(crate) status_message: Option<(String, std::time::Instant)>,
    /// Yanked (copied) clips, for paste and for cross-track layering. One
    /// entry from `y` on a clip; a whole arrangement from `y` on the track
    /// label. Each clip keeps its own `start_tick`, which is what lets `P`
    /// lay the set onto another track on exactly the bars it came from.
    pub(crate) yanked_clips: Vec<crate::state::Clip>,
    /// The row each yanked clip came from, counted down the shown tracks
    /// from the top one's: several clips yanked off several tracks land on
    /// as many, in the same order. A clip with no row here lands on the
    /// track pasted to.
    pub(crate) yanked_rows: Vec<usize>,
    /// The held clip's run of h/l, J/K or edge keys, one gesture — see
    /// `clip_ride`.
    pub(crate) clip_ride: Option<clip_ride::Ride>,
    /// The runs of razor pieces each audio track's engine clips were last
    /// told, by mixer id — so a run is sent only when the clips change it.
    /// See `App::reconcile_fades`.
    pub(crate) sent_runs: std::collections::HashMap<usize, Vec<Option<phosphor_core::clip::ClipRun>>>,
    /// Set by `Y`: the yanked clip is to be laid down linked to the clip
    /// it came from. `y` clears it — a plain copy is the safe default.
    pub(crate) yanked_link: Option<crate::state::LinkedYank>,
    /// One sequencer step, yanked with everything on it — chord, voicing,
    /// gate, accent — waiting for `p` on another grid position.
    pub(crate) seq_step_clip: Option<phosphor_core::pattern::Step>,
    /// A whole pattern, yanked from the instrument row, waiting for `p` on
    /// any sequencer — this track's or another's.
    pub(crate) seq_pattern_clip: Option<Box<phosphor_core::pattern::PatternBlock>>,
    /// A sampler pad or one sound off it, waiting for `p` on any key of any
    /// sampler. See [`phosphor_app::sampler::clipboard`].
    pub(crate) sampler_clip: Option<phosphor_app::sampler::clipboard::SamplerClip>,
    /// A run of panel controls — an organ's drawbar set, a CS-80's channel —
    /// yanked with `y` on its page, waiting for `p` on another of the same
    /// shape. See `panel_clip`.
    pub(crate) panel_clip: Option<panel_clip::PanelClip>,
    /// A run of digits dialling an organ's drawbars: the mark the run's
    /// steps are folded back to, so the whole registration is one press of
    /// `u`, and the step the run left newest.
    pub(crate) organ_dial: Option<(u64, u64)>,
    /// What the Phosphor Deck is holding — its SHIFT, its pad mode, its
    /// faders' grip. See `deck`.
    pub(crate) deck: deck::DeckState,
    /// What the deck's pads are right now, for the MIDI callback: notes
    /// from a base, or steps. See [`phosphor_app::surface::pads`].
    pub(crate) deck_pads: Arc<phosphor_app::surface::pads::PadRoute>,
    /// What the MIDI callbacks are told about learned knobs and pads — which
    /// to keep from the instrument — and the ports' names by number. See
    /// [`phosphor_app::midi_learn::route`].
    pub(crate) learn_route: Arc<phosphor_app::midi_learn::LearnRoute>,
    /// Where the MIDI learn map is kept — `<app dir>/midi-map.json`, or
    /// `None` when there is nowhere to keep it. A field for the reason
    /// `preset_dir` is one: under test it is `None` unless a test points it
    /// at a scratch file, so no suite run reads or writes a player's map.
    pub(crate) midi_map_file: Option<std::path::PathBuf>,
    /// The file on disk would not parse when it was read. The next save
    /// sets it aside first rather than writing over what the player had.
    pub(crate) midi_map_unreadable: bool,
    /// The UI's tap on MIDI input, for step record.
    ///
    /// The audio thread's ring has one consumer and this is not it: the
    /// `midir` callback fills both. `None` when MIDI is off, which is every
    /// test — those call the step-record entry points directly.
    pub(crate) midi_ui_rx: Option<crossbeam_channel::Receiver<phosphor_app::surface::pads::Tap>>,
    /// The mixer track currently auditioning a sampler layer, and how.
    ///
    /// The engine holds a preview until it is told to stop, so something on
    /// this side has to remember that it is running and which track to
    /// address — a track index would go stale the moment one was deleted,
    /// and a mixer id that has gone away is a command the mixer shrugs off.
    /// The mode rides along because a single pass ends on its own and a loop
    /// does not: only one of the two can be left behind.
    pub(crate) sampler_preview: Option<(usize, phosphor_plugin::sample::PreviewMode)>,
    /// Notes with a key still down.
    pub(crate) held_notes: Vec<u8>,
    /// Every note touched since the last one was let go — the chord being
    /// played, which is written when the last finger lifts.
    pub(crate) recorded_notes: Vec<u8>,
    /// Note-ons seen since the recorder last emptied its buffer — by
    /// committing a take, starting, stopping, or discarding a pass. This is
    /// how undo-while-recording knows whether the newest layer is the pass
    /// under the player's fingers or the take that already committed: the
    /// UI's MIDI tap sees every note the recorder can, so a zero here means
    /// the pass is empty. Approximate on purpose — it does not know which
    /// armed track a note landed on — and the cost of being wrong is one
    /// press of `u` peeling the other layer first.
    pub(crate) live_take_notes: usize,
    /// The running count-in began with re-record's clear of the loop
    /// range, the newest undo step: calling the count off takes it back.
    pub(crate) count_in_cleared: bool,
    /// The running count-in is a punch's, which threw the record switch
    /// itself: calling the count off throws it back.
    pub(crate) count_in_armed: bool,
    /// A held edit's one undo step: the song as it was when a ruler point
    /// was picked up or the key cell locked, and what to call the step,
    /// committed when it is let go — see [`App::drop_held_edit`].
    pub(crate) held_edit: Option<(crate::state::undo::StateSlice, &'static str)>,
    /// `'` was pressed: the next digit jumps to that section.
    pub(crate) jump_armed: bool,
    /// What Ctrl+C, Ctrl+X and Ctrl+V need to remember between keys — see
    /// [`standard_keys`].
    pub(crate) standard_keys: standard_keys::Shortcuts,
    /// The mouse: whether it is on, the frame's clickable places, the
    /// pointer — see [`mouse`].
    pub(crate) mouse: mouse::Mouse,
    /// A key pressed for a click or the deck is on its way through the
    /// keys' door — see [`App::press_code`]. The computer keyboard stands
    /// aside for it: a click on M mutes, it does not play the letter.
    pub(crate) pressing: bool,
    /// What the last change moved on the screen, lit and draining — see
    /// [`crate::ui::kit::flash`].
    value_flash: crate::ui::kit::flash::ValueFlash,
    /// When the screen is drawn: only when something on it can have
    /// changed — see [`pace`].
    pub(crate) redraw: pace_signs::Redraw,
    /// Every tempo map sent to the engine that it may still hold. The
    /// audio thread lets go of the old map when a new one arrives; while
    /// this side still holds a reference, that letting go is a count going
    /// down rather than a free on the audio thread. A map is dropped from
    /// here once this is the only reference left.
    pub(crate) tempo_maps_sent: Vec<Arc<phosphor_core::tempo_map::TempoMap>>,
    /// Every chord map the engine may still hold — kept for the same
    /// reason as `tempo_maps_sent`.
    pub(crate) chord_maps_sent: Vec<Arc<phosphor_core::chord_map::ChordMap>>,
    /// The overrun count last read from the engine, and how long the top
    /// bar keeps warning after it moves. A single overrun is a spike; the
    /// warning holding for a few seconds is what makes a *pattern* of them
    /// visible to an ear that only knows "everything sounds slow".
    pub(crate) audio_overruns_seen: u32,
    pub(crate) audio_warn_until: Option<std::time::Instant>,
    /// Where the background update check leaves a newer crates.io version for
    /// the UI to read. The slot is allocated here — an empty `Arc<Mutex<_>>`
    /// costs nothing and touches no network — but the thread that fills it is
    /// spawned only from the real launch path (see [`crate::run`]), so a
    /// headless app has an update slot that stays `None` forever.
    pub(crate) update_notice: crate::update::UpdateNotice,
    /// The receiving end of the mixer command channel, kept alive only when
    /// there is no mixer to own it — which is only ever in tests, since a
    /// test app drives no engine: no device, and no silent clock either.
    ///
    /// Without it, a headless send goes to a disconnected channel and a test
    /// cannot tell "the UI told the audio thread" from "the UI updated its
    /// own copy and nothing else". That distinction is the difference between
    /// a control that works and one that only looks like it does.
    #[cfg(test)]
    pub(crate) mixer_rx: Option<crossbeam_channel::Receiver<MixerCommand>>,
}

/// How many retired instruments, effects and clips can be in flight back
/// from the audio thread at once — a burst of deletions between two frames.
/// An undo rebuilds a track's clips by taking every one away first, so it is
/// room for a few whole tracks of them. One more is dropped on the audio
/// thread, as everything was before.
const RETIRE_CAPACITY: usize = 4 * phosphor_core::mixer::CLIP_ROOM;

/// What the bottom bar says when the cue's outputs 3/4 would not open and
/// the device was opened as it is instead.
const CUE_NOT_OPENED: &str = "outputs 3/4 would not open \u{b7} no cue this time \u{b7} Space G";

/// What the engine gets built from once the device has had its say.
struct AudioFormat {
    /// The rate and block size the engine actually runs at.
    config: EngineConfig,
    /// The largest block the audio callback can be handed — what the mixer's
    /// buffers are sized to, so `Mixer::process` never has to grow one.
    max_buffer_frames: usize,
    /// Set when the device would not take the requested format, so the
    /// divergence reaches the player instead of being inaudible until they
    /// notice the whole session is sharp.
    notice: Option<String>,
}

impl AudioFormat {
    /// `granted` is `None` when there is no device at all — `--no-audio`, or
    /// a backend that would not open. Then there is nothing to follow and
    /// nothing to override the request, so `AudioRequest::without_device`
    /// fills the gaps; nothing is listening to the result, so nothing can be
    /// out of tune.
    fn resolve(request: AudioRequest, granted: Option<StreamFormat>) -> Self {
        let Some(format) = granted else {
            let config = request.without_device();
            return Self {
                config,
                max_buffer_frames: config.buffer_size as usize,
                notice: None,
            };
        };
        Self {
            config: EngineConfig::from(format),
            max_buffer_frames: format.max_buffer_frames as usize,
            notice: format.divergence_notice(),
        }
    }
}

impl App {
    /// Create the app with a splash screen shown during init.
    /// Enters alternate screen once — `run()` reuses it.
    pub fn new_with_splash(request: AudioRequest, enable_audio: bool, enable_midi: bool) -> Result<Self> {
        terminal::enable_raw_mode()?;
        let mut screen = crate::console::screen();
        execute!(screen, EnterAlternateScreen, crossterm::cursor::Hide)?;
        let backend = CrosstermBackend::new(screen);
        let mut splash_terminal = Terminal::new(backend)?;

        // Show splash while we init
        crate::splash::show_splash(&mut splash_terminal)?;

        // Now init — splash stays visible on screen
        let app = Self::new(request, enable_audio, enable_midi);

        // Clean up splash terminal (raw mode stays, alternate screen stays)
        // App::run will create its own terminal on the same alternate screen
        drop(splash_terminal);
        let _ = terminal::disable_raw_mode();

        Ok(app)
    }

    /// `request` is anything that can name an [`AudioRequest`]: the command
    /// line's optional pair, or a concrete [`EngineConfig`] for the headless
    /// tests, which open no device and so have nothing to follow.
    pub fn new(request: impl Into<AudioRequest>, enable_audio: bool, enable_midi: bool) -> Self {
        let request = request.into();
        // The moment this run began, for telling what an earlier one left
        // half written (see `phosphor_app::process::started`).
        let _ = phosphor_app::process::started();
        let (mixer_tx, mixer_rx) = mixer_command_channel();
        let (clip_tx, clip_rx) = clip_snapshot_channel();

        // With audio running the mixer is the only receiver and this stays
        // `None`: a second receiver on the same channel would take commands
        // the mixer needs, since each message goes to exactly one of them.
        #[cfg(test)]
        let mixer_rx_test = (!enable_audio).then(|| mixer_rx.clone());

        // The device is opened first, before anything is built from a sample
        // rate, because the device is the one that decides what the sample
        // rate is. `request` is what was asked for on the command line, and
        // is usually empty; building the engine from it while the stream runs
        // at something else detunes the whole application by the ratio
        // between them.
        //
        // `--no-audio` never gets here at all, so it queries no device.
        //
        // The cue on outputs 3/4 is the one thing that opens the device
        // wider than its own default, and only when this machine chose it.
        let cue_route = if cfg!(test) {
            phosphor_core::cue::CueRoute::Off
        } else {
            phosphor_app::config::read(phosphor_app::audio_track::setup::CUE_KEY)
                .and_then(|v| v.as_str().map(phosphor_core::cue::CueRoute::from_label))
                .unwrap_or_default()
        };
        let cue = Arc::new(phosphor_core::cue::CueOut::new(cue_route));
        let wide = cue_route == phosphor_core::cue::CueRoute::Outs34;
        // The devices this computer chose on the setup card. Only a run
        // with sound looks at the system's: `--no-audio`, and every test,
        // list none.
        let devices: Box<dyn phosphor_core::devices::AudioDevices> = if enable_audio && !cfg!(test) {
            Box::new(phosphor_core::devices::SystemDevices)
        } else {
            Box::new(phosphor_core::devices::DeviceList::default())
        };
        let mut chosen = if cfg!(test) { Chosen::default() } else { Chosen::saved() };
        let output_name =
            if enable_audio { audio_devices::resolve_saved(&mut chosen, Side::Output, devices.as_ref()) } else { None };
        // A device that will not open wide is opened as it is: the setting
        // is kept, the main plays on 1/2, and the player is told. A chosen
        // device that will not open at all gives way to the system default,
        // and the card says so.
        let mut cue_notice = None;
        let mut backend = enable_audio
            .then(|| {
                let open = |name: Option<&str>| {
                    phosphor_core::cpal_backend::wide_or_as_is(wide, |w| CpalBackend::open(request, w, name))
                };
                let (mut opened, mut fell_back) = open(output_name.as_deref());
                if opened.is_err() && output_name.is_some() {
                    chosen.output_missing = true;
                    (opened, fell_back) = open(None);
                }
                if fell_back {
                    cue_notice = Some(CUE_NOT_OPENED.to_string());
                }
                opened
            })
            .transpose()
            .unwrap_or_else(|e| {
                tracing::warn!("Failed to init audio: {e}");
                None
            });

        let AudioFormat { config, max_buffer_frames, notice: format_notice } =
            AudioFormat::resolve(request, backend.as_ref().map(CpalBackend::format));
        // What the engine was actually built at, every launch. The rate is
        // not visible anywhere in the UI, and "it sounds a bit sharp" is a
        // hard thing to debug without it written down.
        crate::debug_log::log(
            "AUDIO",
            &format!(
                "engine at {}Hz, blocks up to {} frames, device: {}, channels: {}",
                config.sample_rate,
                max_buffer_frames,
                if backend.is_some() { "yes" } else { "none" },
                backend
                    .as_ref()
                    .map_or_else(|| "-".into(), |b| b.channels().to_string()),
            ),
        );
        if let Some(notice) = format_notice.as_deref() {
            crate::debug_log::log("AUDIO", notice);
        }

        let engine = Arc::new(Engine::with_command_tx(config, mixer_tx.clone()));
        let transport = engine.transport.clone();
        let limiter_gr = Arc::new(GrMeter::new());
        let playground_meter = Arc::new(phosphor_core::mixer::playground::PlaygroundMeter::default());
        let follow_status = Arc::new(phosphor_core::mixer::FollowStatus::default());

        let midi_status = Arc::new(MidiStatus::new());
        let (midi_tx, midi_rx) = midi_ring_buffer();
        // Shared by every port's callback and the computer keyboard, which
        // plays with no port open at all.
        let midi_tx = Arc::new(std::sync::Mutex::new(midi_tx));

        // Start MIDI input FIRST so the controller can finish its init burst
        let (midi_ui_tx, midi_ui_rx) = crossbeam_channel::unbounded();
        let deck_pads = Arc::new(phosphor_app::surface::pads::PadRoute::default());
        let learn_route = Arc::new(phosphor_app::midi_learn::LearnRoute::default());
        let midi_inputs = if enable_midi {
            Some(crate::midi_in::MidiInputs::start(
                Arc::clone(&midi_tx),
                midi_ui_tx,
                Arc::clone(&deck_pads),
                Arc::clone(&learn_route),
                midi_status.clone(),
            ))
        } else {
            drop(midi_ui_tx);
            None
        };

        // Brief pause to let MIDI controller finish sending init data
        if midi_inputs.as_ref().is_some_and(|m| m.any()) {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }

        // What the interface is, for the setup card and the recorder. The
        // input is opened later, by whatever first needs it.
        let mut audio_setup = phosphor_app::audio_track::setup::AudioSetup::silent(
            config.sample_rate,
            if enable_audio {
                "no audio device \u{b7} check the output and start again"
            } else {
                "no audio (--no-audio) \u{b7} armed audio tracks can't record"
            },
        );
        let mut input_handoff = None;
        let mut computer_handoff = None;
        // Start audio engine — flush any stale MIDI before first callback
        let mut retired = None;
        let mut silent_clock = None;
        let mut engine_drive = None;
        let mut device_runs = false;
        // The engine runs whether or not a device opened: with none, the
        // silent clock drives it, so the playhead, the sequencer and
        // recording still move. Only a test app drives nothing — its tests
        // read the mixer's commands themselves (`mixer_rx`).
        if backend.is_some() || !cfg!(test) {
            let panic_flag = engine.panic_flag.clone();
            let vu_levels = engine.vu_levels.clone();

            // Create the mixer. Sized for the largest block the device says it
            // may deliver, not for the block we asked for: growing a buffer
            // inside `Mixer::process` is a heap allocation on the audio thread.
            let mut mixer = Mixer::new(
                mixer_rx,
                vu_levels.clone(),
                clip_tx,
                config.sample_rate,
                max_buffer_frames,
            );
            mixer.set_limiter_gr_meter(limiter_gr.clone());
            mixer.set_playground_meter(Arc::clone(&playground_meter));
            mixer.set_follow_status(Arc::clone(&follow_status));
            // What the mix is done with comes back here to be dropped,
            // rather than being freed — or a plugin destroyed — on the
            // audio thread. See `phosphor_core::mixer::Retired`.
            let (retire_tx, retire_rx) = crossbeam_channel::bounded(RETIRE_CAPACITY);
            mixer.retire_into(retire_tx);
            retired = Some(retire_rx);

            let mut engine_audio = EngineAudio::with_mixer(
                &config,
                mixer,
                Some(midi_rx),
                panic_flag,
                vu_levels,
            );
            // The callback reports missed deadlines into the shared
            // counter; the top bar turns them into a warning the player
            // can see. Silent overruns stretch time — see the counter's
            // doc for the field report that taught this.
            engine_audio.wire_overruns(engine.shared.overruns.clone());
            // Drain and discard any MIDI events that arrived during init
            engine_audio.flush_midi();
            if let Some(backend) = backend.as_ref() {
                let (handoff, takes_input) = crossbeam_channel::bounded(1);
                engine_audio.take_input_from(takes_input);
                input_handoff = Some(handoff);
                let (handoff, takes_computer) = crossbeam_channel::bounded(1);
                engine_audio.take_computer_from(takes_computer);
                computer_handoff = Some(handoff);
                audio_setup.output = Some(backend.device_name());
                audio_setup.no_input = None;
                audio_setup.outputs = backend.channels();
                audio_setup.most_outputs = backend.most_outputs();
            }

            let drive = EngineDrive::new(engine_audio, transport.clone());
            engine_drive = Some(Arc::clone(&drive));
            // A stream that would not start is no device at all; one that
            // started is watched, in case it never calls or stops calling.
            let start = |backend: &mut CpalBackend| audio_devices::start_stream(backend, &drive, &cue);
            device_runs = backend.as_mut().is_some_and(start);
            // Opened wide for the cue and would not start: the device as it
            // is, at the rate the engine was built for, rather than silence
            // every launch for a setting.
            if !device_runs && wide && backend.is_some() {
                let opened_name = backend.as_ref().map(CpalBackend::device_name);
                let narrow = CpalBackend::open(request, false, opened_name.as_deref())
                    .ok()
                    .filter(|b| b.sample_rate() == config.sample_rate);
                if let Some(mut narrow) = narrow {
                    device_runs = start(&mut narrow);
                    if device_runs {
                        audio_setup.outputs = narrow.channels();
                        cue_notice = Some(CUE_NOT_OPENED.to_string());
                        backend = Some(narrow);
                    }
                }
            }
            silent_clock = SilentClock::start(drive, config.sample_rate, max_buffer_frames, device_runs)
                .inspect_err(|e| tracing::warn!("Failed to start the silent clock: {e}"))
                .ok();
        }

        audio_setup.nudge_ms = if cfg!(test) {
            0
        } else {
            phosphor_app::config::read(phosphor_app::audio_track::setup::NUDGE_KEY)
                .and_then(|v| v.as_i64())
                .map_or(0, |ms| ms as i32)
        };
        audio_setup.cue = cue;
        audio_setup.chosen = chosen;
        // The computer's own sound: the system's only with a device to
        // record it beside, and never in a test.
        let computer_audio: Box<dyn phosphor_core::computer_audio::ComputerAudio> =
            if computer_handoff.is_some() && !cfg!(test) {
                Box::new(phosphor_app::audio_track::computer::system_capture())
            } else {
                let why = if enable_audio { "no sound device" } else { "no audio (--no-audio)" };
                Box::new(phosphor_core::computer_audio::NoComputerAudio(why.into()))
            };
        audio_setup.computer.availability = computer_audio.availability();
        audio_setup.computer.terminal =
            phosphor_app::audio_track::computer::terminal_name(std::env::var("TERM_PROGRAM").ok().as_deref());
        let mut nav = NavState::new(state::initial_tracks());
        nav.audio_setup = audio_setup;
        nav.playground.meter = playground_meter;
        nav.midi_sync.status = follow_status;
        // A learned layout is this computer's, kept as a preference.
        if !cfg!(test) {
            let saved = phosphor_app::config::read(phosphor_app::computer_keys::LAYOUT_PREF);
            nav.computer_keys = phosphor_app::computer_keys::ComputerKeys::new(saved.as_ref().and_then(|v| v.as_str()));
            // Which devices this player looks at as panels rather than faces.
            let views = phosphor_app::config::read(phosphor_app::device::VIEWS_PREF);
            nav.device_views = phosphor_app::device::DeviceViews::from_pref(views.as_ref());
            // What the effect panels show of the signal through them.
            let analyser = phosphor_app::config::read(phosphor_app::analyser::VIEW_PREF);
            nav.analyser_view = phosphor_app::analyser::View::from_pref(analyser.as_ref());
            // Where the MIDI clock goes is how this studio is wired.
            nav.midi_out.clock = midi_out::clock_prefs();
        }
        // MIDI out: the sender thread, and its ring handed to the engine.
        // Only the live engine is given one, so a render never plays a
        // synth.
        let midi_out = enable_midi.then(|| {
            let (out, tx) = midi_out::MidiOut::start();
            let _ = mixer_tx.send(MixerCommand::SetMidiOut(tx));
            out
        });
        // The UI reads the limiter's gain reduction the same way it reads a
        // track's meter: through a handle onto audio-thread state.
        nav.limiter_gr = limiter_gr.clone();
        nav.sample_rate = config.sample_rate;
        // This thread is where the song's plugins live — see
        // `phosphor_host::live` — and they are activated for what the
        // engine actually runs at, before any of them is built.
        phosphor_app::plugins::host::live::set_audio_config(phosphor_app::plugins::host::AudioConfig {
            sample_rate: f64::from(config.sample_rate),
            max_block: max_buffer_frames,
            offline: false,
        });
        // The two send buses and the master are strips in the mixer, not
        // tracks: the command carries their kind, and the mixer files each
        // one where it belongs. Without this the buses have no meters, no
        // return level and nowhere to put an effect.
        for track in &nav.tracks {
            if let (true, Some(handle)) = (track.is_bus(), track.handle.clone()) {
                let _ = mixer_tx.send(MixerCommand::AddTrack { kind: track.kind, handle });
            }
        }

        let mut app = Self {
            engine,
            nav,
            running: true,
            _audio_backend: backend,
            sound: sound_watch::SoundWatch::new(silent_clock, enable_audio, device_runs),
            audio_input: None,
            // A crashed run's waiting recordings are swept by the real
            // launch, once it knows which a saved version still names — see
            // `versions`.
            recorder: input_handoff.is_some().then(|| {
                use phosphor_app::audio_track::scratch;
                phosphor_app::audio_track::recorder::Recorder::start(config.sample_rate, scratch::folder())
            }),
            input_handoff,
            devices,
            computer_audio,
            computer_handoff,
            computer_capture: None,
            computer_retry: None,
            computer_quiet: None,
            computer_rest: None,
            computer_agreed: !cfg!(test)
                && phosphor_app::config::read(phosphor_app::audio_track::computer::AGREED_KEY).and_then(|v| v.as_bool()) == Some(true),
            chop_bridge: None,
            chop_listening: None,
            note_render: None,
            drive: engine_drive,
            request,
            max_buffer_frames,
            pending_both: None,
            _midi_status: midi_status,
            midi_inputs,
            sync: midi_sync::SyncMemory::default(),
            keys_ring: midi_tx,
            #[cfg(test)]
            midi_keyboard_stand_in: false,
            #[cfg(test)]
            live_sent: Vec::new(),
            deck_out: enable_midi.then(crate::deck_out::DeckOut::new),
            midi_out,
            next_track_id: 0,
            clip_rx,
            track_shape: phosphor_core::mixer::TrackShape::new(config.sample_rate, max_buffer_frames),
            pads_gone: Vec::new(),
            session_path: None,
            untitled_stem: None,
            pending_open: None,
            versions: phosphor_app::versions::Keeper::default(),
            pending_version: None,
            hangup: crate::hangup::Hangup::default(),
            preset_dir: phosphor_app::preset::default_dir(),
            // Not read under test: a suite run by someone with kits of their
            // own would otherwise find them on every Drum Rack's kit knob.
            // A test that wants a library points this at a scratch folder.
            kits_dir: if cfg!(test) { None } else { phosphor_app::paths::kits_dir() },
            kits_in_engine: std::collections::HashMap::new(),
            retired_kits: Vec::new(),
            audio_pins: phosphor_app::audio_track::pins::Pins::new(),
            browse_sessions: None,
            browse_samples: None,
            browse_imports: None,
            table_import: wavetable_tables::TableImport::default(),
            audio_import: audio_import::AudioImport::default(),
            screen_w: 80,
            pending_save: None,
            voice_offer: None,
            export_job: None,
            plugin_scan: None,
            crashed_plugin: None,
            plugin_wait: None,
            retired,
            compensated: phosphor_core::mixer::Latencies::default(),
            listen_watch: None,
            aim_job: None,
            aim_pending: None,
            pitch_listen: None,
            stretch: phosphor_app::stretch::Renders::default(),
            loop_tempo_for: None,
            freeze_job: None,
            bounce_job: None,
            print_job: None,
            engine_frozen: Vec::new(),
            frozen_keys_seen: 0,
            key_in_hand: None,
            unfreeze_replay: None,
            unfreeze_asked: None,
            pattern_ask: None,
            pattern_landing: None,
            export_dir: cfg!(test).then(|| {
                std::env::temp_dir().join(format!("phosphor-exports-{}", std::process::id()))
            }),
            set_recorder: phosphor_app::playground::record::SetRecorder::default(),
            // A device that would not take the requested format says so on the
            // bottom bar. Stderr is not available here — it would be painted
            // over by the UI — and silence is how the mismatch went unnoticed.
            status_message: format_notice.or(cue_notice).map(|m| (m, std::time::Instant::now())),
            yanked_clips: Vec::new(),
            yanked_rows: Vec::new(),
            clip_ride: None,
            sent_runs: std::collections::HashMap::new(),
            yanked_link: None,
            sampler_clip: None,
            panel_clip: None,
            organ_dial: None,
            deck: deck::DeckState::default(),
            deck_pads,
            learn_route,
            midi_map_file: if cfg!(test) { None } else { phosphor_app::paths::midi_map_file() },
            midi_map_unreadable: false,
            seq_step_clip: None,
            seq_pattern_clip: None,
            midi_ui_rx: enable_midi.then_some(midi_ui_rx),
            sampler_preview: None,
            held_notes: Vec::new(),
            recorded_notes: Vec::new(),
            live_take_notes: 0,
            count_in_cleared: false,
            count_in_armed: false,
            held_edit: None,
            jump_armed: false,
            standard_keys: Default::default(),
            mouse: Default::default(),
            pressing: false,
            value_flash: Default::default(),
            redraw: Default::default(),
            tempo_maps_sent: Vec::new(),
            chord_maps_sent: Vec::new(),
            audio_overruns_seen: 0,
            audio_warn_until: None,
            update_notice: std::sync::Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            mixer_rx: mixer_rx_test,
        };

        // What a new session's returns start with: the plate reverb on A
        // and the synced delay on B, all wet — see
        // `phosphor_app::fx::bus_default_chain`.
        for index in 0..app.nav.tracks.len() {
            if app.nav.tracks[index].is_bus() && !app.nav.tracks[index].fx_chain.is_empty() {
                app.install_chain(index);
            }
        }
        app.reload_kit_library();
        app.load_midi_map();
        // Knob moves are recorded at the tick the engine plays when they
        // arrive, read from the transport itself.
        app.nav.automation.record.set_clock(Arc::clone(&app.engine.transport));
        // The MIDI clock this computer follows, if it follows one.
        app.start_following();
        app
    }

    /// How long a status message stays on the bottom bar.
    ///
    /// Long enough to read a file path, short enough that the key hints it
    /// covers come back before they are missed.
    const STATUS_TIMEOUT: Duration = Duration::from_secs(4);

    /// The status message if it is still current, `None` once it has expired.
    #[cfg(test)]
    pub(crate) fn live_status(&self) -> Option<&str> {
        Self::live(&self.status_message)
    }

    /// [`App::live_status`] of a message on its own, so the frame can read
    /// it while it lends the mouse's map to the drawing.
    fn live(message: &Option<(String, std::time::Instant)>) -> Option<&str> {
        message
            .as_ref()
            .filter(|(_, at)| at.elapsed() < Self::STATUS_TIMEOUT)
            .map(|(msg, _)| msg.as_str())
    }

    /// Everything the UI has sent to the audio thread since the last drain.
    #[cfg(test)]
    pub(crate) fn drain_mixer_commands(&self) -> Vec<MixerCommand> {
        let Some(rx) = self.mixer_rx.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        while let Ok(cmd) = rx.try_recv() {
            out.push(cmd);
        }
        out
    }

    /// Execute a single action. Used by the test harness.
    /// Future: the key handler should map keys→actions then call this.
    #[allow(dead_code)]
    pub(crate) fn execute_action(&mut self, action: crate::actions::Action) {
        use crate::actions::Action;

        match action {
            // Global
            Action::Quit => self.request_quit(),
            Action::OpenSpaceMenu => { self.nav.toggle_space_menu(); }
            Action::CloseSpaceMenu => { self.nav.space_menu.open = false; }
            Action::NextPane => { self.nav.focus_next_pane(); }
            Action::PrevPane => { self.nav.focus_prev_pane(); }

            // Space menu
            Action::SpaceMenuUp => { self.nav.move_up(); }
            Action::SpaceMenuDown => { self.nav.move_down(); }
            Action::SpaceMenuSelect => {
                if let Some(sa) = self.nav.enter() {
                    self.handle_space_action(sa);
                }
            }
            Action::SpaceMenuSwitchTab => { self.nav.space_menu.switch_section(); }
            Action::SpaceMenuKey(ch) => {
                if let Some(sa) = self.nav.space_menu_handle(ch) {
                    self.handle_space_action(sa);
                }
            }

            // Transport
            Action::PlayPause => {
                self.toggle_play_pause();
            }
            Action::ToggleRecord => self.toggle_record_switch(),
            Action::ToggleMetronome => self.toggle_metronome(),
            Action::Panic => {
                self.panic_everything();
            }
            Action::Save => { /* future */ }

            // Loop editor
            Action::FocusLoopEditor => {
                self.nav.loop_editor.focus();
            }
            Action::LoopToggleEnabled => {
                self.nav.loop_editor.toggle_enabled();
                self.sync_loop_to_transport();
                self.log_transport_state();
            }
            Action::LoopStartLeft => {
                self.edit_loop_range(|l, map| l.move_start_left(map));
            }
            Action::LoopStartRight => {
                self.edit_loop_range(|l, map| l.move_start_right(map));
            }
            Action::LoopEndLeft => {
                self.edit_loop_range(|l, map| l.move_end_left(map));
            }
            Action::LoopEndRight => {
                self.edit_loop_range(|l, map| l.move_end_right(map));
            }
            Action::LoopUnfocus => {
                self.nav.loop_editor.unfocus();
            }

            // Track navigation
            Action::MoveUp => { self.nav.move_up(); }
            Action::MoveDown => { self.nav.move_down(); }
            Action::MoveLeft => {
                self.nav.move_left();
                self.send_synth_param_update();
            }
            Action::MoveRight => {
                self.nav.move_right();
                self.send_synth_param_update();
            }
            Action::Select => {
                if self.nav.fx_menu.open {
                    self.fx_menu_choose();
                } else {
                    self.nav.enter();
                }
            }
            Action::Back => { self.nav.escape(); }

            // Track controls
            Action::ToggleMute => { self.nav.toggle_mute(); }
            Action::ToggleSolo => {
                if let Some(refusal) = self.nav.toggle_solo() {
                    self.flash(refusal);
                }
            }
            Action::ToggleArm => { self.toggle_arm(); }
            Action::ToggleLoopRecord => { self.toggle_loop_record(); }

            // Instrument
            Action::AddInstrument => {
                self.nav.instrument_modal.open_for_track();
            }
            Action::InstrumentSelect => {
                if let Some(pick) = self.nav.add_choice() {
                    self.add_pick(pick);
                }
            }
            Action::InstrumentCancel => {
                self.nav.instrument_modal.close();
            }

            // Clip view
            Action::CycleTab => { self.nav.cycle_tab(); }

            // Synth params
            Action::ParamUp => { self.nav.move_up(); }
            Action::ParamDown => { self.nav.move_down(); }
            Action::ParamDecrease => {
                self.nav.move_left();
                self.send_synth_param_update();
            }
            Action::ParamIncrease => {
                self.nav.move_right();
                self.send_synth_param_update();
            }

            Action::None => {}
        }
    }

    pub fn run(&mut self) -> Result<()> {
        terminal::enable_raw_mode()?;
        let mut screen = crate::console::screen();
        execute!(screen, EnterAlternateScreen, crossterm::cursor::Hide)?;
        let backend = CrosstermBackend::new(screen);
        let mut terminal = Terminal::new(backend)?;
        let result = self.run_on(&mut terminal);

        // Restore terminal — always runs even if main_loop errored
        crate::console::report_key_releases(false);
        crate::console::capture_mouse(false);
        crate::console::mark_pastes(false);
        let _ = terminal::disable_raw_mode();
        let _ = execute!(
            terminal.backend_mut(),
            LeaveAlternateScreen,
            crossterm::cursor::Show
        );
        self.hangup.finished();

        result
    }

    /// The run itself, on whatever screen `terminal` is — the terminal's,
    /// or a window's (see [`crate::window`]) — and everything kept or let
    /// go of on the way out, before the screen is handed back.
    pub(crate) fn run_on<H: crate::window::Host>(&mut self, terminal: &mut Terminal<H>) -> Result<()> {
        // Clean up any phantom clips from previous sessions
        self.sync_dedup_to_audio();
        // Sync initial loop range to transport
        self.sync_loop_to_transport();
        crate::console::capture_mouse(self.mouse.on);
        crate::console::mark_pastes(true);

        // Install panic hook that restores terminal before printing the panic
        let original_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            // The terminal back first, so the message below reaches it
            // rather than the log.
            crate::console::leave();
            original_hook(info);
        }));

        let result = self.main_loop(terminal);
        // Quitting mid-export: stop the render and wait for it, so its
        // `.part` files go with it rather than being left in the folder.
        self.abandon_export();
        self.abandon_aim();
        self.abandon_pitch_listen();
        self.abandon_freeze();
        self.abandon_bounce();
        self.abandon_note_render();
        self.abandon_print();
        self.abandon_table_import();
        self.abandon_audio_import();
        // A set being recorded is kept, whole to the last frame heard: the
        // engine is told to stop first, so the writer ends at that mark
        // rather than waiting on a ring that keeps filling.
        let mut stop = engine_build::Commands::new();
        self.set_recorder.stop(&mut stop);
        self.send_built(|commands| commands.extend(stop));
        self.set_recorder.finish();
        // A version being written is finished — and a hangup's take and
        // changes kept — before the recordings a version may name are
        // touched.
        self.finish_versions(self.hangup.raised());
        // Preferences changed in the last moment, saved before the end.
        phosphor_app::config::flush();
        // Recordings never saved into a song go with the run. The writer
        // finishes what it has first, so nothing is written into the
        // folder after it is removed.
        if let Some(recorder) = self.recorder.take() {
            recorder.finish();
        }
        phosphor_app::audio_track::scratch::remove(|| self.untitled_audio());
        result
    }

    fn main_loop<H: crate::window::Host>(&mut self, terminal: &mut Terminal<H>) -> Result<()> {
        // How long the last frame's work took, the wait for a key left
        // out: a slow one throws no sparks (see `phosphor_app::motion`).
        let mut frame_ms: u64 = 0;
        // An event was handled since the last pass: the screen answers it.
        let mut input = false;
        // A closed terminal or a `kill` ends the run the way a quit does,
        // after `run` has kept the changes.
        while self.running && !self.hangup.raised() {
            let frame_start = std::time::Instant::now();
            // The session ending under a window is its terminal hanging up:
            // the run ends, and `run_on` keeps the changes on the way out.
            if terminal.backend_mut().session_ending() {
                self.hangup.raise();
                continue;
            }
            // A window's close button is the quit key: it asks first when
            // the song has changed, and the window stays until answered.
            if terminal.backend_mut().close_asked() {
                self.request_quit();
            }
            if let Some(words) = terminal.backend_mut().take_notice() {
                self.flash(words);
            }
            self.nav.tick();
            self.nav.sync_clip_view_target();
            self.refresh_ghost_notes();
            self.tick_practice();
            // Which pattern is playing, and where in it — decided on the
            // audio thread, so it is read back rather than guessed at.
            self.nav.sync_sequencers_from_audio();
            // What was played since the last frame, for a sequencer that is
            // armed. Drained whether or not anything is armed, so the channel
            // cannot grow while a controller is idling.
            if let Some(words) = self.midi_inputs.as_mut().and_then(|m| m.poll()) {
                self.flash(format!("MIDI: {words}"));
            }
            self.refresh_deck_lights();
            self.poll_midi_sync();
            self.poll_midi_out();
            // A controller's message is answered on the screen as a key is.
            input |= self.poll_step_record();
            self.tick_computer_keys();
            // A start or a stop with nothing played across it still begins
            // a new run for Space+K, and a run's end is where it stopped:
            // a comparison and a store a frame.
            self.follow_transport_for_capture(phosphor_midi::clock::now_micros());
            self.poll_audio_overruns();
            self.follow_count_in();
            self.poll_sound();
            self.poll_update_notice();
            // A settings or practice file found damaged, and what was done
            // about it: one atomic load a frame when there is nothing. Held
            // while the launch card or a question has the screen, so the
            // bar says it where it can be read.
            if !self.nav.whats_new.open && !self.nav.question_is_up() {
                if let Some(words) = phosphor_app::player_file::take_notice() {
                    self.flash(words);
                }
            }
            self.poll_export();
            self.poll_plugins();
            self.follow_tempo();
            self.tick_playground();
            self.poll_freeze();
            self.poll_bounce();
            self.poll_chop_listening();
            self.poll_note_render();
            self.poll_print();
            self.poll_aim();
            self.poll_pitch();
            self.poll_table_import();
            self.poll_audio_import();
            self.follow_computer();
            self.poll_recorder();
            self.tick_versions(std::time::Instant::now());
            self.poll_input_clips();
            self.poll_pattern_landing();
            self.audio_pins.release_unused();
            self.nav.sync_tracks_to_audio();

            // Poll for recorded clip snapshots from the audio thread
            let is_recording = self.engine.transport.is_recording();
            let mut committed_while_recording = false;
            while let Ok(snap) = self.clip_rx.try_recv() {
                let take_track = snap.track_id;
                self.receive_take(snap, is_recording);
                // An overdub into a linked copy went into every copy.
                self.sync_take_copies(take_track);
                // A commit emptied the recorder's buffer: the in-flight pass
                // is whatever gets played from here on.
                if is_recording {
                    self.live_take_notes = 0;
                    // The pass is a take: the flash below and the
                    // transport's `take N` count it.
                    self.nav.take_count += 1;
                    committed_while_recording = true;
                }
            }
            // A recorder that had to record with nowhere to put it: never
            // seen in practice, but a take lost without a word is the one
            // thing a player must never meet.
            if let Some(mid) = self.clip_rx.starved() {
                let name = self.nav.tracks.iter().find(|t| t.mixer_id == Some(mid)).map_or("a track", |t| t.name.as_str());
                let name = phosphor_app::state::elide_right(name, 28);
                self.flash(format!("recording ran out of room on {name}"));
            }
            // Say that a layer landed, and that it is one keypress deep. An
            // invisible take stack is a take stack nobody trusts.
            if committed_while_recording && self.nav.undo_stack.top_is_take() {
                self.flash(format!("take {} · u undoes", self.nav.take_count));
            }
            // ...unless it took a clip out of its group, which is the news.
            if let Some(words) = self.nav.take_left_link.take() {
                self.flash(words);
            }

            let snapshot = self.engine.transport.snapshot();

            let term_size = terminal.size()?;
            let term_h = term_size.height;
            let term_w = term_size.width;
            // The tempo, for the panels that have to say what a synced setting
            // means in milliseconds — the map's tempo where the playhead is.
            // Read here rather than stored on an edit, so a tempo the player
            // changes from the top bar, or a change the playhead plays into,
            // moves the delay's readout in the same frame.
            self.nav.playhead_ticks = self.engine.transport.position_ticks();
            self.nav.tempo_bpm = self.nav.tempo.bpm_at(self.nav.playhead_ticks) as f32;
            self.follow_layout(term_w, term_h);
            // The roll turns its page when the playhead leaves it.
            self.follow_roll(&snapshot);
            // The meters' peak ticks, peak numbers and clip lights, read off
            // the strips once for the frame about to be drawn — and whether
            // any of them shows something, so the screen follows the fall,
            // or an armed input may light one at any moment.
            let meters =
                self.nav.meters.update(&self.nav.tracks, snapshot.playing, phosphor_midi::clock::now_micros() / 1_000);
            // ...and motion's sparks, readouts and scope, the same way.
            self.follow_motion(&snapshot, frame_ms);
            // ...and the signal through the effect whose panel is open.
            self.follow_analyser(phosphor_midi::clock::now_micros() / 1_000);
            // ...and the keys a wingman lights on the roll.
            self.follow_wingman(&snapshot);
            // ...and the automation lanes: overrides seen, the engine told.
            self.follow_automation();
            // ...and the song's name, for the transport — copied only when
            // it changes, so a frame that is the same song allocates nothing.
            let name = self.session_path.as_deref().and_then(|p| p.file_stem()).and_then(|s| s.to_str())
                .or(self.untitled_stem.as_deref());
            if self.nav.song_name.as_deref() != name {
                self.nav.song_name = name.map(str::to_string);
            }
            terminal.backend_mut().song_shown(self.nav.song_name.as_deref(), self.nav.undo_stack.is_changed());

            // Drawn only when something on the screen can have changed —
            // see `pace`. The rest of the pass above runs either way.
            let now = terminal.backend().now();
            let signs = self.pace_signs(&snapshot, std::mem::take(&mut input), meters, now);
            if self.redraw.pace.wants_frame(now, signs) {
                self.draw_frame(terminal, &snapshot, now, frame_ms)?;
                frame_ms = frame_start.elapsed().as_millis() as u64;
            }

            // Up to the pace's wait for the first event — a frame's while
            // the screen moves, longer at rest — and none for the rest:
            // everything already waiting is handled before the next redraw.
            let mut wait = self.redraw.pace.wait(now);
            let mut failed = None;
            let host = terminal.backend_mut();
            input |= 0 < self.drain_input((term_w, term_h), || {
                match host.next_event(std::mem::take(&mut wait)) {
                    Ok(event) => event,
                    Err(e) => {
                        failed = Some(e);
                        None
                    }
                }
            });
            if let Some(e) = failed {
                return Err(e.into());
            }
        }
        Ok(())
    }
}

/// Keep `next` — a map about to go to the engine — until the engine has
/// let go of it, and let go of the ones it has finished with: what the
/// audio thread drops is then a count going down, never a free.
pub(crate) fn hold_until_released<T>(sent: &mut Vec<Arc<T>>, next: &Arc<T>) {
    sent.retain(|held| Arc::strong_count(held) > 1);
    sent.push(Arc::clone(next));
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_core::cpal_backend::Requested;

    /// A device sitting at 48000 with blocks of its own choosing.
    fn following(sample_rate: u32) -> StreamFormat {
        StreamFormat {
            sample_rate,
            buffer_size: None,
            max_buffer_frames: 4096,
            channels: 2,
            sample_rate_request: Requested::Unasked,
            buffer_size_request: Requested::Unasked,
        }
    }

    /// A device answering a request, one way or the other.
    fn answering(sample_rate: u32, rate: Requested, block: Requested, pinned: u32) -> StreamFormat {
        StreamFormat {
            sample_rate,
            buffer_size: Some(pinned),
            max_buffer_frames: 4096,
            channels: 2,
            sample_rate_request: rate,
            buffer_size_request: block,
        }
    }

    /// The default: nothing on the command line, so the engine is built at
    /// whatever the device was already set to and the device is left alone.
    #[test]
    fn asking_for_nothing_runs_at_the_devices_rate() {
        let resolved = AudioFormat::resolve(AudioRequest::follow_device(), Some(following(48000)));
        assert_eq!(resolved.config.sample_rate, 48000);
        assert_ne!(
            resolved.config.sample_rate,
            EngineConfig::default().sample_rate,
            "the no-device fallback must not leak into the path where there is a device"
        );
    }

    /// ...and says nothing about it. Following the device is the ordinary
    /// case; a line on every launch is a line nobody reads.
    #[test]
    fn following_the_device_is_silent() {
        let resolved = AudioFormat::resolve(AudioRequest::follow_device(), Some(following(48000)));
        assert!(resolved.notice.is_none());
    }

    /// The defect, in one assertion: the engine was built from the command
    /// line while the stream ran at the device's rate. 44100 into a 48000
    /// stream is every note 1.47 semitones sharp and 120 BPM playing at 130.6.
    #[test]
    fn a_device_that_disagrees_decides_the_rate() {
        let request = AudioRequest { sample_rate: Some(22050), buffer_size: None };
        let resolved = AudioFormat::resolve(
            request,
            Some(answering(48000, Requested::Refused(22050), Requested::Unasked, 64)),
        );
        assert_eq!(resolved.config.sample_rate, 48000);
        assert_ne!(resolved.config.sample_rate, request.sample_rate.unwrap());
    }

    #[test]
    fn a_device_that_agrees_gives_what_was_asked_for() {
        let request = AudioRequest { sample_rate: Some(44100), buffer_size: Some(64) };
        let resolved = AudioFormat::resolve(
            request,
            Some(answering(44100, Requested::Granted, Requested::Granted, 64)),
        );
        assert_eq!(resolved.config, EngineConfig { buffer_size: 64, sample_rate: 44100 });
        assert!(resolved.notice.is_none(), "nothing to report when the request stood");
    }

    #[test]
    fn a_device_that_disagrees_says_so() {
        let resolved = AudioFormat::resolve(
            AudioRequest { sample_rate: Some(22050), buffer_size: None },
            Some(answering(48000, Requested::Refused(22050), Requested::Unasked, 64)),
        );
        let notice = resolved.notice.expect("a silent divergence is the bug");
        assert!(notice.contains("48000"), "{notice}");
        assert!(notice.contains("22050"), "{notice}");
    }

    #[test]
    fn a_clamped_block_size_is_reported_too() {
        let resolved = AudioFormat::resolve(
            AudioRequest { sample_rate: None, buffer_size: Some(4) },
            Some(answering(48000, Requested::Unasked, Requested::Refused(4), 15)),
        );
        assert_eq!(resolved.config.buffer_size, 15);
        assert!(resolved.notice.is_some());
    }

    /// Buffers are sized for the largest block the device admits to, not for
    /// the one we asked for — a bigger block arriving means `Mixer::process`
    /// grows a Vec on the audio thread.
    #[test]
    fn buffers_are_sized_for_the_devices_largest_block() {
        let resolved = AudioFormat::resolve(AudioRequest::follow_device(), Some(following(48000)));
        assert_eq!(resolved.max_buffer_frames, 4096);
    }

    /// `--no-audio`, and the backend that would not open, both land here.
    #[test]
    fn without_a_device_the_defaults_stand() {
        let resolved = AudioFormat::resolve(AudioRequest::follow_device(), None);
        assert_eq!(resolved.config, EngineConfig::default());
        assert_eq!(resolved.max_buffer_frames, EngineConfig::default().buffer_size as usize);
        assert!(resolved.notice.is_none());
    }

    /// ...but a request made without a device is still honoured, since there
    /// is nothing to overrule it.
    #[test]
    fn without_a_device_what_was_asked_for_still_stands() {
        let resolved = AudioFormat::resolve(
            AudioRequest { sample_rate: Some(96000), buffer_size: Some(256) },
            None,
        );
        assert_eq!(resolved.config, EngineConfig { buffer_size: 256, sample_rate: 96000 });
    }

    /// The same thing end to end: a headless app opens no device, so it runs
    /// at the no-device numbers.
    #[test]
    fn a_headless_app_runs_at_the_no_device_defaults() {
        let app = App::new(AudioRequest::follow_device(), false, false);
        assert_eq!(app.engine.config, EngineConfig::default());
        assert!(
            app.live_status().is_none(),
            "no device means no format to complain about"
        );
    }

    /// The test apps hand `App::new` concrete numbers rather than a request,
    /// and with no device those numbers are what it runs at.
    #[test]
    fn a_headless_app_honours_concrete_numbers() {
        for config in [
            EngineConfig { buffer_size: 64, sample_rate: 44100 },
            EngineConfig { buffer_size: 256, sample_rate: 96000 },
        ] {
            let app = App::new(config, false, false);
            assert_eq!(app.engine.config, config);
            assert!(app.live_status().is_none());
        }
    }
}
