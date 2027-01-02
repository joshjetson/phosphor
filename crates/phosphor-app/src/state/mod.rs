//! TUI navigation state — focus, cursors, selection, leader keys, FX.
//!
//! Navigation:
//!   Space+N  → jump to component (1=Tracks, 2=ClipView)
//!   Tab      → cycle focus between components
//!   j/k      → vertical nav
//!   h/l      → horizontal nav
//!   Enter    → select / activate / open menus
//!   Esc      → back out one level

pub mod add_browser;
pub mod fx_browser;
pub mod arrange;
mod audio_clip;
pub mod audio_fade;
pub mod audio_import;
mod audio_landing;
mod clip_loop;
pub mod clip_join;
pub mod clip_union;
pub mod clip_link;
pub mod clip_marks;
pub mod comp;
pub mod punch;
pub mod take_lanes;
pub mod clip_place;
pub mod context_menu;
pub mod lane_grid;
pub mod magnet;
mod automation;
pub mod groove;
pub mod note_card;
pub mod pitch_view;
mod velocity;
pub mod groups;
mod midi_fx;
mod section;
mod clip_view;
mod chop_view;
pub mod export_panel;
pub mod dream_panel;
pub mod favourites_view;
pub mod library_view;
mod file_picker;
mod help;
pub mod history;
mod input_modal;
mod picker_purpose;
pub mod narrowing;
pub mod plugin_browser;
pub mod control_search;
pub mod ruler;
pub mod razor;
pub mod rack_clipboard;
pub mod returns;
pub mod side_picker;
pub mod channel_eq;
pub mod mixer_view;
mod space_menu;
pub mod strip_cells;
pub mod strip_panel;
mod space_search;
pub use space_search::SpaceHit;
mod input;
mod loop_editor;
pub mod meter_hold;
pub mod live_keys;
pub mod note_order;
mod timeline_view;
mod menu;
mod preset_modal;
mod sampler_view;
mod track;
mod track_element;
mod transport_ui;
pub mod undo;
mod whats_new;

pub use add_browser::{InstrumentModal, InstrumentPick};
pub use fx_browser::FxMenu;
pub use audio_clip::{frames_between, tick_after_frames, AudioClip, AudioTake};
pub use audio_landing::Placed;
pub use clip_link::{LinkBlock, LinkCensus, LinkPaste, LinkedYank};
pub use automation::*;
pub use midi_fx::*;
pub use section::*;
pub use chop_view::*;
pub use clip_view::*;
pub use file_picker::*;
pub use help::*;
pub use input_modal::*;
pub use picker_purpose::*;
pub use plugin_browser::{PluginBrowser, PluginScanView};
pub use space_menu::*;
pub use input::*;
pub use loop_editor::*;
pub use timeline_view::*;
pub use menu::*;
pub use preset_modal::*;
pub use sampler_view::*;
pub use track::*;
pub use transport_ui::*;
pub use whats_new::*;
mod bank_row;
mod navigation;
mod params;
pub use params::{PanelView, PANEL_STEP, PANEL_STRIDE};
mod take;
mod track_ops;
pub use track_ops::{initial_tracks, FxAdd};

use phosphor_core::project::TrackKind;

// ── Panes ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Transport,
    Tracks,
    ClipView,
}

impl Pane {
    pub fn number(self) -> u8 {
        match self {
            Self::Transport => 1,
            Self::Tracks => 2,
            Self::ClipView => 3,
        }
    }

    pub fn from_number(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::Transport),
            2 => Some(Self::Tracks),
            3 => Some(Self::ClipView),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Transport => Self::Tracks,
            Self::Tracks => Self::ClipView,
            Self::ClipView => Self::Transport,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Self::Transport => Self::ClipView,
            Self::Tracks => Self::Transport,
            Self::ClipView => Self::Tracks,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::Tracks => "tracks",
            Self::ClipView => "clip",
        }
    }
}

// ── Full Nav State ──

/// The tracks pane's rows until the front end has measured the screen.
pub const MAX_VISIBLE_TRACKS: usize = 5;

#[derive(Debug)]
pub struct NavState {
    /// The audio callback has been missing its deadline lately. Set each
    /// frame from the engine's overrun counter; the top bar shows it. A
    /// starved callback does not glitch, it stretches time, and time
    /// stretching with every number still right reads as "the whole
    /// application is broken" — this flag is the difference between that
    /// mystery and one glance.
    pub audio_struggling: bool,
    /// Sound was expected but no device is playing: the silent clock is
    /// keeping time, so everything moves and nothing is heard. The top bar
    /// says so — moving with no sound otherwise reads as a muted track.
    pub audio_silent: bool,
    /// A count-in is clicking down: where the take will start, in ticks.
    /// Mirrored from the transport each frame and as a count begins or is
    /// called off, for the mode tag and the bottom bar.
    pub counting_in: Option<i64>,
    pub focused_pane: Pane,
    pub track_cursor: usize,
    /// Where a Shift+J/K selection of tracks began; the cursor is its other
    /// end. `None` when nothing beyond the cursor's row is selected.
    pub track_anchor: Option<usize>,
    /// The clips selected beside the cursor's, by their track's mixer id
    /// and their start — see [`clip_marks`].
    pub clip_marks: Vec<(usize, i64)>,
    /// The first row the tracks pane shows.
    pub track_scroll: usize,
    /// How many rows the tracks pane has room for — the terminal's height
    /// less everything else on the screen, told by the front end each frame.
    pub track_rows: usize,
    pub track_selected: bool,
    pub track_element: TrackElement,
    pub number_buf: NumberBuffer,
    pub space_menu: SpaceMenu,
    pub clip_view: ClipViewState,
    pub clip_view_visible: bool,
    /// (track_idx, clip_idx) shown in clip view.
    pub clip_view_target: Option<(usize, usize)>,
    /// FX menu state (per-track fx button).
    pub fx_menu: FxMenu,
    pub instrument_modal: InstrumentModal,
    pub loop_editor: LoopEditor,
    /// The stretch of the song the track lanes show.
    pub timeline: TimelineView,
    /// Razor mode on the lanes (`t`) and where its cut line stands.
    pub razor: razor::Razor,
    /// The fades mode on a held audio clip (`f`), when it is on — see
    /// [`audio_fade`].
    pub fade_mode: Option<audio_fade::FadeMode>,
    /// Whether clips on the lanes snap — to the grid and, by the magnet,
    /// to the edges near them (see [`magnet`]). `#` switches it; saved
    /// with the song, on unless the song says otherwise.
    pub clip_snap: bool,
    /// The grid clips snap to on the lanes: `None` is auto, the finest
    /// still a column wide (see [`lane_grid`]). Saved with the song.
    pub lane_grid: Option<LoopStep>,
    /// The right-click menu, while it is up (see [`context_menu`]).
    pub context_menu: Option<context_menu::ContextMenu>,
    /// The song's tempo and signature map — where the bars are, what the
    /// tempo is where. The one copy the screen asks; the engine holds the
    /// same `Arc`, sent whole whenever it changes.
    pub tempo: std::sync::Arc<phosphor_core::tempo_map::TempoMap>,
    /// The song's chord track, as the ruler edits it. The engine's form is
    /// built from it on every change.
    pub chords: crate::chords::ChordTrack,
    /// The chord track's engine form as last sent to the engine — what the
    /// ghost notes, a print, a render and a freeze read. Set only where the
    /// front end sends it, so it is never out of step with what plays.
    pub chord_map: std::sync::Arc<phosphor_core::chord_map::ChordMap>,
    /// The ruler strip: the tempo and signature rows, and their cursor.
    pub ruler: ruler::Ruler,
    pub transport_ui: TransportUiState,
    pub tracks: Vec<TrackState>,
    /// Text input modal (for save/open file paths).
    pub input_modal: InputModal,
    /// The file tree: opening a project, or putting a sound on a pad.
    ///
    /// Beside the input modal rather than inside it, because it is a list
    /// and not a field — and because `/` swaps one for the other, which
    /// only works while they are two things.
    pub file_picker: FilePicker,
    /// Confirmation modal (for delete actions).
    pub confirm_modal: ConfirmModal,
    /// Undo/redo stack.
    pub undo_stack: undo::UndoStack,
    /// The piano roll's tool card while it is up — quantize, groove and
    /// the note tools with settings — and every card's settings, kept for
    /// the run. See [`note_card`].
    pub note_card: Option<note_card::OpenCard>,
    pub card_settings: note_card::CardSettings,
    /// The take editor's view, `-- PITCH --`, on an audio clip.
    pub pitch: pitch_view::PitchView,
    /// The export panel (Space+B) and the export it may be running.
    pub export: export_panel::ExportPanel,
    /// User preset browser for the track under the cursor.
    pub preset_modal: PresetModal,
    /// Every favourite of every instrument (Space F). The list itself is
    /// the add browser's — `instrument_modal.prefs.favourites`.
    pub favourites_view: favourites_view::FavouritesView,
    /// The Dream Synth's library — the banks on this computer — and its
    /// panel's cursor. See [`crate::dream`].
    pub dream: dream_panel::DreamPanel,
    /// The library (Space L): every sound in Phosphor, found as it is
    /// typed.
    pub library: library_view::LibraryView,
    /// The player's own drum kits, in list order — what a Drum Rack's kit
    /// knob steps into past the machines. Read from disk at startup and
    /// again after a kit is saved or deleted; see [`crate::kits`].
    pub kit_library: Vec<std::sync::Arc<crate::kits::UserKit>>,
    /// Whether the selected track element is "locked" for editing — Enter
    /// locks, Esc releases. While locked, h/l edits that element instead of
    /// navigating between elements, which is the same shape as the
    /// transport's BPM field and the loop editor.
    ///
    /// One flag rather than one per element: `track_element` already says
    /// *which* element the keys go to, so a second flag would only make it
    /// possible to have two things locked at once.
    pub element_locked: bool,
    /// Grace counter: set to the number of armed tracks when recording stops.
    /// Decremented as each valid snapshot is accepted. Prevents stale snapshots
    /// while allowing final recording commits from all tracks to come through.
    pub recording_grace: usize,
    /// Set when the last take landed over a linked clip and made it a clip
    /// of its own — it ran past the clip, or a copy is frozen: the words
    /// that say so, for the screen to show once.
    pub take_left_link: Option<String>,
    /// Set when the kit knob moved a drum sequencer's rows, or a row the
    /// player re-pointed had no sound on the new kit: the patterns to send
    /// and the words to show, for the front end to take once. See
    /// [`crate::sequencer::kit_rows`].
    pub kit_rows_followed: Option<crate::sequencer::kit_rows::Followed>,
    /// Takes committed since this recording started — the "pass 3" the top
    /// of the roll reads out, so the layer stack has a visible depth.
    pub take_count: usize,
    /// What R does to the loop range it is about to record over: `false`
    /// layers onto what is there (overdub, the default), `true` clears the
    /// range first so the take starts clean (re-record).
    pub record_replace: bool,
    /// The punch: recording kept to the loop brace, and the bars of
    /// pre-roll R plays before it. See [`punch`].
    pub punch: punch::Punch,
    /// The punch's range when the recording now landing began — see
    /// [`NavState::landing_punch`]. Where the player is, never saved.
    pub punch_recorded: Option<(i64, i64)>,
    /// Everything the keyboard has played lately, recording or not, for
    /// Space+K to keep. See [`crate::capture`].
    pub capture: crate::capture::Capture,
    /// The computer keyboard as a MIDI keyboard (Ctrl+K). See
    /// [`crate::computer_keys`].
    pub computer_keys: crate::computer_keys::ComputerKeys,
    /// Which devices the player has switched from their face to their
    /// panel. A preference of this machine's — see [`crate::device`].
    pub device_views: crate::device::DeviceViews,
    /// The viewed clip as the MIDI rack will play it — dim "ghost" notes
    /// behind the real ones, so the roll tells the truth when a chord or
    /// arp device is transforming playback. Recomputed when the clip, the
    /// rack, or the view changes; empty when no device is active.
    pub ghost_notes: Vec<phosphor_core::clip::NoteSnapshot>,
    /// Which (track, clip) the ghosts were rendered for.
    pub ghost_for: Option<(usize, usize)>,
    /// Set by anything that may change what the rack would play; the main
    /// loop re-renders and clears it.
    pub ghost_dirty: bool,
    /// The chord device's progression editor, when it is open.
    pub prog_editor: ProgEditor,
    /// The (track, clip) already warned about sitting above the chord
    /// split, so the flash fires once per clip rather than every frame.
    pub split_warned_for: Option<(usize, usize)>,
    /// The MIDI effect `y` copied in a rack, settings and all, for `p`.
    pub midi_fx_copied: Option<MidiFxInstance>,
    /// The sends, effect or chain `y` copied in a rack.
    pub rack_copied: rack_clipboard::RackClipboard,
    /// The practice room — the "fingers" trainer.
    pub practice: crate::practice::Room,
    /// Source mode: a sampler track is playing an instrument so that a pad
    /// can be recorded from it.
    ///
    /// A mode rather than state of record — what the *pad* remembers about
    /// its source lives on the pad and goes into the session. Here because
    /// the banner, the mode line and the pad strip all have to say that it
    /// is on, and they are handed the navigation state and nothing else.
    pub sampler_source: Option<Box<crate::sampler::capture::SourceMode>>,
    /// The chop screen, while a chop is being set up over a sampler's pads.
    /// A mode like source mode, and here for the same reason: the screen,
    /// the mode line and the hint bar all read it from the navigation state.
    pub sampler_chop: Option<Box<ChopScreen>>,
    /// The mixer id of a sampler made for a chop still being set up: kept
    /// out of every save until the chop lands, so a save mid-chop never
    /// writes an empty sampler the player did not make.
    pub unsaved_track: Option<usize>,
    /// The Phosphor Deck's line: what is locked and what its eight knobs
    /// are. `None` until a deck has been used, so a keyboard-only screen
    /// never changes.
    pub deck_strip: Option<String>,
    /// The lifted loop section, waiting for `p`.
    pub section_clip: Option<SectionClipboard>,
    /// What the master limiter is taking off, ready to draw.
    ///
    /// The audio thread's end of this is in `Mixer`; the ballistics have
    /// already been applied there, because only the audio thread sees every
    /// sample — see `phosphor_core::fx::GrBallistics`. Held here rather than
    /// passed to the renderer because it is exactly the same kind of thing as
    /// a track's `TrackHandle`: a window onto the audio thread that the UI
    /// reads whenever it happens to draw.
    ///
    /// A `NavState` with no mixer behind it — every headless test — reads
    /// zero, which is the truth for a mixer that is not running.
    pub limiter_gr: std::sync::Arc<phosphor_core::fx::GrMeter>,
    /// What the track meters hold between frames: peak ticks, peak numbers
    /// and clip lights. See [`meter_hold`].
    pub meters: meter_hold::MeterHolds,
    /// What the song is called — its file's name, or the name a MIDI file
    /// opened as a new song will be offered under — for the transport to
    /// show; `None` for a song that has neither yet.
    pub song_name: Option<String>,
    /// The keys the player is holding down, for the piano roll's keys to
    /// light under the fingers. See [`live_keys`].
    pub live_keys: live_keys::LiveKeys,
    /// The rate the engine is running at.
    ///
    /// Here because a panel that draws a filter's response has to design it
    /// at the rate the audio thread designed it at: the same EQ drawn at
    /// 44.1 and rendered at 48 is a different curve, most visibly in the top
    /// octave where every matched design bends. Set once, from the device.
    pub sample_rate: u32,
    /// The tempo where the playhead is, mirrored for the panels that have to
    /// *say* what a setting means rather than only send it.
    ///
    /// The audio thread reads the tempo from the transport and the map, once
    /// a block, and never from here — this is the copy the delay's panel uses
    /// to answer "a dotted eighth is how many milliseconds?", which is a
    /// question only a person asks. Refreshed every frame from [`Self::tempo`]
    /// at the playhead, the same map the top bar draws its BPM from, so the
    /// two can never disagree.
    pub tempo_bpm: f32,
    /// Where the playhead is, in ticks, mirrored once a frame beside
    /// `tempo_bpm` for the panels drawn without the transport — the
    /// chordulator's chord lane lights the chord it is under.
    pub playhead_ticks: i64,
    /// The slot whose sidechain key is being monitored in place of its
    /// track's own output: the track by mixer id, and the slot on it.
    ///
    /// **One, and the type is what says so.** An `Option` cannot hold two, so
    /// "only one key listen at a time" is not a rule anybody has to remember.
    /// The audio thread keeps the same field and clears it on a transport
    /// stop; this is the mirror the status bar and the track strip blink from.
    /// Never written to a session — it is a monitoring switch, not a setting.
    pub key_listen: Option<phosphor_core::fx::KeyListen>,
    /// The compressor's sidechain source picker, while it is up. See
    /// [`side_picker`].
    pub side_picker: Option<side_picker::SidePicker>,
    /// Tune learning a scale from the keyboard, while it listens.
    pub tune_learn: Option<crate::fx::tune::learn::Learn>,
    /// What the player's own MIDI controllers have been taught: the map of
    /// learned knobs and pads, a learn waiting for one, and the list of them.
    /// A preference of the machine's, never written to a session — see
    /// [`crate::midi_learn`].
    pub midi_learn: crate::midi_learn::LearnState,
    /// The saved versions list behind Space+U, while it is up.
    pub versions: crate::versions::Browser,
    /// The undo history behind Space+Z, while it is up.
    pub history: history::UndoHistory,
    /// The "what's new" card, shown once after an update.
    ///
    /// Closed and empty in every headless build: it is filled only by the real
    /// launch path, after it has read the last-seen version off disk, so no
    /// test ever meets it by accident. See [`crate::whats_new`].
    pub whats_new: WhatsNewCard,
    /// The first-run tour's cards, while one is up. Closed in every
    /// headless build: only the real launch, or "tour" in help, starts it.
    pub tour: crate::tour::Tour,
    /// A newer version found on crates.io, ready for the bottom bar to name,
    /// or `None` when there is nothing newer (the ordinary case, and every
    /// headless build — only the real launch's background check ever sets it).
    pub update_available: Option<String>,
    /// Whether the player has dismissed the update notice this session. The
    /// notice is a courtesy, not an alarm; once waved away it stays away until
    /// the next launch.
    pub update_dismissed: bool,
    /// What the plugin scan last found, and its progress while one runs.
    /// Empty in every headless build: only the real launch scans.
    pub plugin_scan: PluginScanView,
    /// A search for a control by name on a plugin's panel, while one is
    /// being typed. See [`control_search`].
    pub control_search: Option<control_search::ControlSearch>,
    /// Plugins picked recently, newest first — they lead the plugin lists.
    /// A preference of the machine's (`config.json`), not of the song.
    pub recent_plugins: Vec<crate::plugins::PluginId>,
    /// The audio interface: devices, the input, how late it is. See
    /// [`crate::audio_track::setup`].
    pub audio_setup: crate::audio_track::setup::AudioSetup,
    /// MIDI out: the external-synth panel, the ports there are and the
    /// clock's settings. See [`crate::midi_out::panel`].
    pub midi_out: crate::midi_out::panel::Panel,
    /// Following a MIDI clock: the input followed and what the engine says
    /// of it. See [`crate::midi_sync`].
    pub midi_sync: crate::midi_sync::MidiSync,
    /// The LFO panel while it is up, and the LFO settings `y` copied. See
    /// [`crate::lfo::panel`].
    pub lfo: crate::lfo::panel::LfoUi,
    /// The playground's circles, decks and cue. See [`crate::playground`].
    pub playground: crate::playground::PlaygroundState,
    /// The playground's screen while it is up: its cursor, the add list,
    /// the circle copied. See [`crate::playground::screen`].
    pub playground_screen: crate::playground::screen::Screen,
    /// What each wavetable synth's engine was last handed — its tables and
    /// the tap its modulation is published into, by mixer id. See
    /// [`crate::wavetable::engines`].
    pub wavetable_engines: crate::wavetable::engines::Engines,
    /// The wavetable synth's modulation gestures: the source list, a chip
    /// carried, a depth held, the routings list. See
    /// [`crate::wavetable::gesture`].
    pub wavetable_mod: crate::wavetable::gesture::ModUi,
    /// The table the editor is on, worked out a frame at a time so an edit
    /// costs only its own frames. See [`crate::wavetable::table_cache`].
    pub table_cache: Option<crate::wavetable::table_cache::TableCache>,
    /// The screen moving with the music: the setting, the sparks, the
    /// readouts and the scope's reading. Off in every headless build —
    /// only the real launch reads the player's setting. See
    /// [`crate::motion`].
    pub motion: crate::motion::Motion,
    /// The keys a wingman lights on the roll, read once a frame. See
    /// [`crate::wingman`].
    pub wingman: crate::wingman::Wingman,
    /// The master's mono check and its panel's loudness reading.
    pub master: crate::master_meter::MasterWatch,
    /// The signal through the effect whose panel is open, while one is
    /// and the view is on; and the view, one for every panel. See
    /// [`crate::analyser`].
    pub analyser: Option<Box<crate::analyser::Analyser>>,
    pub analyser_view: crate::analyser::View,
    /// The mixer, Space 4: every strip side by side. See [`mixer_view`].
    pub mixer: mixer_view::MixerView,
    /// The automation lanes' view on the tracks pane, and the follow that
    /// tells the engine the lanes. See [`crate::envelope`].
    pub automation: crate::envelope::view::View,
    /// A comp's take lanes under its track. See [`take_lanes`].
    pub take_lanes: take_lanes::TakeLanes,
}

impl NavState {
    pub fn new(tracks: Vec<TrackState>) -> Self {
        Self {
            audio_struggling: false,
            audio_silent: false,
            counting_in: None,
            focused_pane: Pane::Tracks,
            track_cursor: 0,
            track_anchor: None,
            clip_marks: Vec::new(),
            track_scroll: 0,
            track_rows: MAX_VISIBLE_TRACKS,
            track_selected: false,
            track_element: TrackElement::Label,
            number_buf: NumberBuffer::new(),
            space_menu: SpaceMenu::new(),
            clip_view: ClipViewState::new(),
            clip_view_visible: false,
            clip_view_target: None,
            fx_menu: FxMenu::new(),
            instrument_modal: InstrumentModal::new(),
            loop_editor: LoopEditor::new(),
            timeline: TimelineView::default(),
            razor: razor::Razor::default(),
            fade_mode: None,
            clip_snap: true,
            lane_grid: None,
            context_menu: None,
            tempo: std::sync::Arc::new(phosphor_core::tempo_map::TempoMap::default()),
            chords: crate::chords::ChordTrack::default(),
            chord_map: std::sync::Arc::default(),
            ruler: ruler::Ruler::default(),
            transport_ui: TransportUiState::new(),
            tracks,
            input_modal: InputModal::new(),
            file_picker: FilePicker::new(),
            confirm_modal: ConfirmModal::new(),
            undo_stack: undo::UndoStack::new(),
            note_card: None,
            card_settings: note_card::CardSettings::default(),
            pitch: pitch_view::PitchView::default(),
            export: export_panel::ExportPanel::default(),
            preset_modal: PresetModal::new(),
            favourites_view: favourites_view::FavouritesView::default(),
            // In memory until the launch reads the player's files.
            dream: dream_panel::DreamPanel::default(),
            library: library_view::LibraryView::default(),
            kit_library: Vec::new(),
            element_locked: false,
            recording_grace: 0,
            take_left_link: None,
            kit_rows_followed: None,
            take_count: 0,
            record_replace: false,
            punch: punch::Punch::Off,
            punch_recorded: None,
            capture: crate::capture::Capture::new(),
            computer_keys: crate::computer_keys::ComputerKeys::new(None),
            device_views: crate::device::DeviceViews::default(),
            ghost_notes: Vec::new(),
            ghost_for: None,
            ghost_dirty: true,
            prog_editor: ProgEditor::default(),
            split_warned_for: None,
            midi_fx_copied: None,
            rack_copied: Default::default(),
            practice: crate::practice::Room::default(),
            sampler_source: None,
            sampler_chop: None,
            unsaved_track: None,
            deck_strip: None,
            section_clip: None,
            limiter_gr: std::sync::Arc::new(phosphor_core::fx::GrMeter::new()),
            meters: meter_hold::MeterHolds::default(),
            song_name: None,
            live_keys: live_keys::LiveKeys::default(),
            sample_rate: 48_000,
            tempo_bpm: 120.0,
            playhead_ticks: 0,
            key_listen: None,
            side_picker: None,
            tune_learn: None,
            midi_learn: crate::midi_learn::LearnState::default(),
            versions: crate::versions::Browser::default(),
            history: history::UndoHistory::default(),
            whats_new: WhatsNewCard::new(),
            tour: crate::tour::Tour::default(),
            update_available: None,
            update_dismissed: false,
            plugin_scan: PluginScanView::default(),
            control_search: None,
            recent_plugins: Vec::new(),
            audio_setup: crate::audio_track::setup::AudioSetup::silent(48_000, "no audio device"),
            midi_out: crate::midi_out::panel::Panel::default(),
            midi_sync: crate::midi_sync::MidiSync::default(),
            lfo: crate::lfo::panel::LfoUi::default(),
            playground: crate::playground::PlaygroundState::default(),
            playground_screen: crate::playground::screen::Screen::default(),
            wavetable_engines: crate::wavetable::engines::Engines::default(),
            wavetable_mod: crate::wavetable::gesture::ModUi::default(),
            table_cache: None,
            motion: crate::motion::Motion::default(),
            wingman: crate::wingman::Wingman::default(),
            master: crate::master_meter::MasterWatch::default(),
            analyser: None,
            analyser_view: crate::analyser::View::default(),
            mixer: mixer_view::MixerView::default(),
            automation: crate::envelope::view::View::default(),
            take_lanes: take_lanes::TakeLanes::default(),
        }
    }

    /// Whether the scope is up, in place of the clip view.
    #[must_use]
    pub fn scope_open(&self) -> bool {
        self.motion.scope.is_some()
    }

    /// Whether the pane under the tracks is drawn: the clip view, or the
    /// scope in its place.
    #[must_use]
    pub fn lower_pane_shown(&self) -> bool {
        self.clip_view_visible || self.scope_open()
    }

    /// The update notice for the bottom bar: `Some` when crates.io has a newer
    /// version and the player has not waved it away yet.
    #[must_use]
    pub fn update_notice(&self) -> Option<&str> {
        if self.update_dismissed {
            return None;
        }
        self.update_available.as_deref()
    }

    /// The kind of effect whose panel is open, if one is.
    ///
    /// Here rather than only on the app so that the renderer can ask it too:
    /// the hint bar has to say `jk knob` over a column of knobs and `hl band`
    /// over the EQ's grid, and those are the same key doing two different
    /// things.
    #[must_use]
    pub fn open_fx_type(&self) -> Option<FxType> {
        let slot = self.clip_view.fx.slot?;
        Some(self.fx_chain_here().get(slot)?.fx_type)
    }

    /// Whether something on the screen is asking the player a question.
    ///
    /// One list rather than one per asker, because everything that has to
    /// stand still while a question is up has to agree about when that is.
    /// The sampler's pad cursor is the reason it exists: a played key moves
    /// it, and "remove kick from pad C4?" answered yes after a stray note
    /// used to remove the snare.
    #[must_use]
    pub fn question_is_up(&self) -> bool {
        self.input_modal.open
            || self.confirm_modal.open
            || self.instrument_modal.open
            || self.file_picker.open
    }

    /// Whether a field that takes typed letters is up: a name or value
    /// prompt, the file picker or the plugin list (both narrow as they are
    /// typed into, even before the first letter), the add browser and the
    /// effects browser (their `/` search, and their digits that add a
    /// recent), or the search on a plugin's panel. The arrow keys walk every
    /// one of them.
    ///
    /// One list, asked by every shortcut that would otherwise fire from the
    /// middle of a word — `u` undoing, `'` arming a section jump — so a new
    /// text field is added here once and every such key stands back from it.
    #[must_use]
    pub fn typing(&self) -> bool {
        self.input_modal.open
            || self.file_picker.open
            || self.control_search.is_some()
            || self.plugin_browser().is_some()
            || (self.space_menu.open && self.space_menu.search.is_some())
            || self.instrument_modal.open
            || self.fx_menu.open
            || self.library.open
    }

    /// Whether the keys belong to a question, a text field or the startup
    /// card, which the computer keyboard stands aside for — Ctrl+K too.
    #[must_use]
    pub fn keys_spoken_for(&self) -> bool {
        self.question_is_up() || self.typing() || self.whats_new.open
    }

    /// Whether the computer keyboard has the keys: on, and nothing over it
    /// that has them instead — the Space menu, or the above. It is back
    /// when they close.
    #[must_use]
    pub fn computer_keys_play(&self) -> bool {
        self.computer_keys.on && !self.space_menu.open && !self.keys_spoken_for()
    }

    /// Whether the clip view's tab holds a control with Enter, so h and l
    /// turn it and Esc lets go of it: a step grid knob, an effect's band,
    /// an instrument's knob, a pad's knob or the trim strip. Tab will not
    /// leave such a tab, and a click elsewhere lets go first.
    #[must_use]
    pub fn tab_holds_a_control(&self) -> bool {
        let cv = &self.clip_view;
        match cv.clip_tab {
            ClipTab::Sequencer => cv.sequencer.locked,
            ClipTab::Fx => cv.fx.locked,
            ClipTab::InstConfig => cv.synth_locked,
            ClipTab::Pads => cv.sampler.locked || cv.sampler.trim.is_some(),
            _ => false,
        }
    }

    /// Whether this track is the one whose key is being monitored.
    #[must_use]
    pub fn is_key_listening(&self, track_index: usize) -> bool {
        self.key_listen.is_some()
            && self.tracks.get(track_index).and_then(|t| t.mixer_id) == self.key_listen.map(|l| l.track)
    }

    /// The name of the track whose key is being monitored, for the status bar.
    #[must_use]
    pub fn key_listen_track_name(&self) -> Option<&str> {
        let id = self.key_listen?.track;
        self.tracks
            .iter()
            .find(|t| t.mixer_id == Some(id))
            .map(|t| t.name.as_str())
    }

    pub fn current_track(&self) -> Option<&TrackState> { self.tracks.get(self.track_cursor) }

    pub fn current_track_mut(&mut self) -> Option<&mut TrackState> {
        self.tracks.get_mut(self.track_cursor)
    }

    pub fn active_clip(&self) -> Option<&Clip> {
        let (ti, ci) = self.clip_view_target?;
        self.tracks.get(ti)?.clips.get(ci)
    }

    pub fn active_clip_mut(&mut self) -> Option<&mut Clip> {
        let (ti, ci) = self.clip_view_target?;
        self.tracks.get_mut(ti)?.clips.get_mut(ci)
    }

    pub fn active_clip_track(&self) -> Option<&TrackState> {
        let (ti, _) = self.clip_view_target?;
        self.tracks.get(ti)
    }

    /// Whether the clip view's main tab is an audio track's — its input
    /// and takes rather than a piano roll. One answer for what is drawn,
    /// what the keys do and what the bottom bar says.
    #[must_use]
    pub fn clip_view_is_audio(&self) -> bool {
        self.clip_view.clip_tab == ClipTab::PianoRoll
            && self.active_clip_track().or_else(|| self.current_track()).is_some_and(TrackState::is_audio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_numbers() {
        assert_eq!(Pane::Transport.number(), 1);
        assert_eq!(Pane::Tracks.number(), 2);
        assert_eq!(Pane::ClipView.number(), 3);
        assert_eq!(Pane::from_number(1), Some(Pane::Transport));
        assert_eq!(Pane::from_number(2), Some(Pane::Tracks));
        assert_eq!(Pane::from_number(3), Some(Pane::ClipView));
        assert_eq!(Pane::from_number(9), None);
    }

    #[test]
    fn track_element_navigation_full() {
        let e = TrackElement::Label;
        assert_eq!(e.move_right(3), TrackElement::Fx);
        assert_eq!(TrackElement::Fx.move_right(3), TrackElement::Volume);
        assert_eq!(TrackElement::Volume.move_right(3), TrackElement::Mute);
        assert_eq!(TrackElement::Mute.move_right(3), TrackElement::Solo);
        assert_eq!(TrackElement::Solo.move_right(3), TrackElement::RecordArm);
        // An audio track's input sits beside its arm switch; the cursor
        // steps over it on every other track (`NavState::move_right`).
        assert_eq!(TrackElement::RecordArm.move_right(3), TrackElement::Input);
        // An instrument track's chord follow sits in the same place; the
        // cursor steps over whichever of the two a track does not have.
        assert_eq!(TrackElement::Input.move_right(3), TrackElement::Follow);
        // The routing cells come between the switches and the clips.
        assert_eq!(TrackElement::Follow.move_right(3), TrackElement::Pan);
        assert_eq!(TrackElement::Pan.move_right(3), TrackElement::SendA);
        assert_eq!(TrackElement::SendA.move_right(3), TrackElement::SendB);
        // A return's pre/post switch and the master's mono check end the
        // routing line; a track steps over them (`TrackState::has_cell`).
        assert_eq!(TrackElement::SendB.move_right(3), TrackElement::MoreSends);
        assert_eq!(TrackElement::MoreSends.move_right(3), TrackElement::PrePost);
        assert_eq!(TrackElement::PrePost.move_right(3), TrackElement::Mono);
        assert_eq!(TrackElement::Mono.move_right(3), TrackElement::Clip(0));
        assert_eq!(TrackElement::Clip(2).move_right(3), TrackElement::Clip(2));
        // ...and a track with no clips stops at the end of the routing
        // line rather than walking off the end of the strip.
        assert_eq!(TrackElement::Mono.move_right(0), TrackElement::Mono);
    }

    #[test]
    fn track_element_left_full() {
        assert_eq!(TrackElement::Clip(0).move_left(), TrackElement::Mono);
        assert_eq!(TrackElement::Mono.move_left(), TrackElement::PrePost);
        assert_eq!(TrackElement::PrePost.move_left(), TrackElement::MoreSends);
        assert_eq!(TrackElement::MoreSends.move_left(), TrackElement::SendB);
        assert_eq!(TrackElement::SendB.move_left(), TrackElement::SendA);
        assert_eq!(TrackElement::SendA.move_left(), TrackElement::Pan);
        assert_eq!(TrackElement::Pan.move_left(), TrackElement::Follow);
        assert_eq!(TrackElement::Follow.move_left(), TrackElement::Input);
        assert_eq!(TrackElement::Input.move_left(), TrackElement::RecordArm);
        assert_eq!(TrackElement::RecordArm.move_left(), TrackElement::Solo);
        assert_eq!(TrackElement::Solo.move_left(), TrackElement::Mute);
        assert_eq!(TrackElement::Mute.move_left(), TrackElement::Volume);
        assert_eq!(TrackElement::Volume.move_left(), TrackElement::Fx);
        assert_eq!(TrackElement::Fx.move_left(), TrackElement::Label);
        assert_eq!(TrackElement::Label.move_left(), TrackElement::Label);
    }

    #[test]
    fn initial_tracks_has_sends_and_master() {
        let tracks = initial_tracks();
        assert_eq!(tracks.len(), 3); // send A + send B + master
        assert_eq!(tracks[0].kind, TrackKind::Return(phosphor_core::fx::ReturnSlot::at(0)));
        assert_eq!(tracks[1].kind, TrackKind::Return(phosphor_core::fx::ReturnSlot::at(1)));
        assert_eq!(tracks[2].kind, TrackKind::Master);
    }

    #[test]
    fn sends_are_at_end() {
        let mut nav = NavState::new(initial_tracks());
        nav.move_down();
        nav.move_down();
        assert_eq!(nav.track_cursor, 2);
        assert_eq!(nav.tracks[nav.track_cursor].kind, TrackKind::Master);
    }

    #[test]
    fn fx_menu_opens_and_closes() {
        let mut nav = NavState::new(initial_tracks());
        // The master, whose chain is empty: Enter on `fx` opens its rack
        // with the add menu over it (on a chain with effects in it, the
        // rack alone).
        nav.track_cursor = 2;
        nav.enter(); // select track
        // Navigate to FX
        nav.move_right(); // -> Fx
        assert_eq!(nav.track_element, TrackElement::Fx);
        nav.enter(); // open FX menu
        assert!(nav.fx_menu.open);

        nav.escape(); // close menu
        assert!(!nav.fx_menu.open);
    }

    /// The menu used to add a placeholder: an entry in the chain with three
    /// made-up parameters and nothing behind it. Now it either produces a
    /// real effect or says why it did not — a slot that does nothing is worse
    /// than no slot, because the player spends the next minute wondering what
    /// they did wrong.
    #[test]
    fn fx_menu_refuses_an_effect_this_build_cannot_make() {
        let mut nav = NavState::new(initial_tracks());
        let initial_count = nav.tracks[0].fx_chain.len();
        nav.enter();
        nav.move_right(); // -> Fx
        nav.enter(); // open menu
        let outcome = nav.fx_menu_select(); // first item
        assert!(!nav.fx_menu.open);
        match outcome {
            crate::state::FxAdd::NotBuilt(fx_type) => {
                assert_eq!(fx_type, FxType::ALL[0]);
            }
            crate::state::FxAdd::Added { fx_type, slot, .. } => {
                // Once the effect exists this is the branch that runs, and
                // the mirror has to have it in the slot it announced.
                assert_eq!(nav.tracks[0].fx_chain.len(), initial_count + 1);
                assert_eq!(nav.tracks[0].fx_chain[slot].fx_type, fx_type);
                return;
            }
            _ => panic!("the menu neither added an effect nor said why not"),
        }
        assert_eq!(
            nav.tracks[0].fx_chain.len(),
            initial_count,
            "a refused effect still took a slot"
        );
    }

    /// Six slots, and the cap is reported rather than enforced by silence.
    #[test]
    fn fx_menu_reports_a_full_chain() {
        let mut nav = NavState::new(initial_tracks());
        nav.tracks[0].fx_chain = (0..phosphor_core::fx::MAX_FX_SLOTS)
            .map(|_| FxInstance::new(FxType::Eq, vec![]))
            .collect();
        assert!(matches!(nav.add_fx(FxType::Reverb), crate::state::FxAdd::ChainFull));
        assert_eq!(nav.tracks[0].fx_chain.len(), phosphor_core::fx::MAX_FX_SLOTS);
    }

    #[test]
    fn clip_view_focus_toggle() {
        let mut nav = NavState::new(initial_tracks());
        // Manually set up clip view (simulating an instrument track being selected)
        nav.clip_view_visible = true;
        nav.clip_view_target = Some((0, 0));

        nav.focus_pane(Pane::ClipView);
        assert_eq!(nav.clip_view.focus, ClipViewFocus::PianoRoll);

        nav.move_left(); // -> FxPanel
        assert_eq!(nav.clip_view.focus, ClipViewFocus::FxPanel);
    }

    #[test]
    fn clip_view_tabs_cycle() {
        let mut nav = NavState::new(initial_tracks());
        // An instrument track's tabs: a return's are its rack and its page.
        nav.tracks.insert(0, TrackState::new("synth", 0, false, TrackKind::Instrument, vec![]));
        nav.focused_pane = Pane::ClipView;
        nav.clip_view.focus = ClipViewFocus::FxPanel;

        // Tab cycles: trk fx → synth → inst config → piano → auto → trk fx
        assert_eq!(nav.clip_view.fx_panel_tab, FxPanelTab::TrackFx);
        nav.cycle_tab();
        assert_eq!(nav.clip_view.fx_panel_tab, FxPanelTab::Synth);
        nav.cycle_tab();
        // Now switches to inst config
        assert_eq!(nav.clip_view.focus, ClipViewFocus::PianoRoll);
        assert_eq!(nav.clip_view.clip_tab, ClipTab::InstConfig);
        nav.cycle_tab();
        // Now switches to piano roll
        assert_eq!(nav.clip_view.clip_tab, ClipTab::PianoRoll);
        nav.cycle_tab();
        assert_eq!(nav.clip_view.clip_tab, ClipTab::Settings);
        nav.cycle_tab();
        // Back to FX panel
        assert_eq!(nav.clip_view.focus, ClipViewFocus::FxPanel);
        assert_eq!(nav.clip_view.fx_panel_tab, FxPanelTab::TrackFx);
    }

    #[test]
    fn arm_toggle() {
        // A bus holds no clips, so nothing can be recorded on it: it never
        // arms.
        let mut nav = NavState::new(initial_tracks());
        assert!(!nav.tracks[0].armed);
        nav.toggle_arm();
        assert!(!nav.tracks[0].armed, "a bus armed");
    }

    #[test]
    fn space_menu_toggle() {
        let mut nav = NavState::new(initial_tracks());
        assert!(!nav.space_menu.open);
        nav.toggle_space_menu();
        assert!(nav.space_menu.open);
        nav.toggle_space_menu();
        assert!(!nav.space_menu.open);
    }

    #[test]
    fn space_menu_handle_pane_jump() {
        let mut nav = NavState::new(initial_tracks());
        nav.toggle_space_menu();
        let action = nav.space_menu_handle('2');
        assert_eq!(nav.focused_pane, Pane::Tracks);
        assert!(action.is_none());
        assert!(!nav.space_menu.open);

        nav.toggle_space_menu();
        let action = nav.space_menu_handle('1');
        assert_eq!(nav.focused_pane, Pane::Transport);
        assert!(action.is_none());
    }

    #[test]
    fn space_menu_handle_play_pause() {
        let mut nav = NavState::new(initial_tracks());
        nav.toggle_space_menu();
        let action = nav.space_menu_handle('p');
        assert_eq!(action, Some(SpaceAction::PlayPause));
        assert!(!nav.space_menu.open);
    }

    #[test]
    fn space_menu_enter_select() {
        let mut nav = NavState::new(initial_tracks());
        nav.toggle_space_menu();
        // The sheet opens on its first group, PLAY: cursor 0 is play/pause.
        let action = nav.enter();
        assert_eq!(action, Some(SpaceAction::PlayPause));
        assert!(!nav.space_menu.open);
    }

    #[test]
    fn space_menu_nav_and_help() {
        let mut nav = NavState::new(initial_tracks());
        nav.toggle_space_menu();
        assert_eq!(nav.space_menu.section, SpaceMenuSection::Actions);
        nav.space_menu.switch_section();
        assert_eq!(nav.space_menu.section, SpaceMenuSection::Help);
        assert_eq!(nav.space_menu.cursor, 0);
    }

    #[test]
    fn number_buffer_commit() {
        let mut buf = NumberBuffer::new();
        buf.push_digit('1');
        assert_eq!(buf.commit(), Some(1));
        buf.push_digit('1');
        buf.push_digit('2');
        assert_eq!(buf.commit(), Some(12));
    }

    #[test]
    fn number_buffer_empty_commit() {
        assert_eq!(NumberBuffer::new().commit(), None);
    }

    #[test]
    fn nav_cursor_bounds() {
        let mut nav = NavState::new(initial_tracks());
        for _ in 0..20 { nav.move_down(); }
        assert_eq!(nav.track_cursor, 2); // 3 bus tracks
    }

    #[test]
    fn enter_escape_track() {
        let mut nav = NavState::new(initial_tracks());
        nav.enter();
        assert!(nav.track_selected);
        nav.escape();
        assert!(!nav.track_selected);
    }

    #[test]
    fn mute_solo_toggle() {
        let mut nav = NavState::new(initial_tracks());
        nav.toggle_mute();
        assert!(nav.tracks[0].muted);
        // A return is always heard: its solo says so and does nothing.
        assert!(nav.toggle_solo().is_some_and(|why| why.contains("always heard")));
        assert!(!nav.tracks[0].soloed);
        nav.tracks.insert(0, TrackState::new("synth", 0, false, TrackKind::Instrument, vec![]));
        assert_eq!(nav.toggle_solo(), None);
        assert!(nav.tracks[0].soloed);
    }

    #[test]
    fn volume_element_in_chain() {
        // Ensure volume is navigable
        let e = TrackElement::Fx;
        assert_eq!(e.move_right(1), TrackElement::Volume);
        assert_eq!(TrackElement::Volume.move_left(), TrackElement::Fx);
    }

    // ── Fader ──

    use phosphor_core::project::{TrackConfig, TrackHandle};

    /// A track wired to an audio-thread handle, so the tests can check the
    /// fader reaches it rather than only the UI mirror.
    fn live_track() -> TrackState {
        let mut t = TrackState::new("t", 0, false, TrackKind::Instrument, vec![]);
        t.handle = Some(std::sync::Arc::new(TrackHandle::new(0, TrackKind::Instrument)));
        t.mixer_id = Some(0);
        t
    }

    fn handle_volume(t: &TrackState) -> f32 {
        t.handle.as_ref().unwrap().config.get_volume()
    }

    /// Every press moves the readout by exactly one dB. This is the property
    /// the dB-stepping exists for: a linear step would round to the same
    /// displayed number several presses in a row.
    #[test]
    fn fader_steps_one_db_per_press() {
        let mut t = live_track();
        // From the default, on the grid since it became -2 dB exactly.
        t.adjust_volume(1);
        let start = t.volume_db().unwrap().round();
        for i in 1..=6 {
            t.adjust_volume(1);
            let db = t.volume_db().unwrap();
            assert!(
                (db - (start + i as f32)).abs() < 0.01,
                "press {i} landed at {db:.3} dB, expected {:.3}",
                start + i as f32
            );
        }
    }

    /// The fader reaches unity exactly, so "no gain change" is a position the
    /// user can actually select rather than one they can only get near.
    #[test]
    fn fader_lands_exactly_on_unity() {
        let mut t = live_track();
        for _ in 0..40 {
            t.adjust_volume(1);
        }
        // At the top; walk back down to 0 dB.
        while t.volume_db().unwrap() > 0.5 {
            t.adjust_volume(-1);
        }
        assert!(
            (t.volume - TrackConfig::UNITY_VOLUME).abs() < 1.0e-3,
            "fader stopped at {} instead of unity",
            t.volume
        );
    }

    /// The travel has ends. Holding `l` cannot push the track past +6 dB, and
    /// holding `h` reaches silence rather than an ever-smaller number.
    #[test]
    fn fader_travel_is_bounded_at_both_ends() {
        let mut t = live_track();
        for _ in 0..200 {
            t.adjust_volume(1);
        }
        assert_eq!(t.volume, TrackConfig::MAX_VOLUME);
        assert_eq!(handle_volume(&t), TrackConfig::MAX_VOLUME);

        for _ in 0..200 {
            t.adjust_volume(-1);
        }
        assert_eq!(t.volume, TrackConfig::MIN_VOLUME);
        assert_eq!(handle_volume(&t), TrackConfig::MIN_VOLUME);

        // And it comes back off the bottom rather than sticking there.
        t.adjust_volume(1);
        assert!(t.volume > 0.0, "fader stuck at silence");
    }

    /// Every press pushes the new position to the audio thread. Without this
    /// the fader moves on screen and nothing happens in the speakers, which
    /// is the state this control was in before.
    #[test]
    fn fader_syncs_to_the_audio_thread() {
        let mut t = live_track();
        for steps in [1, 1, -1, 3, -7] {
            t.adjust_volume(steps);
            assert_eq!(
                handle_volume(&t),
                t.volume,
                "audio thread has {} while the UI shows {}",
                handle_volume(&t),
                t.volume
            );
        }
    }

    /// A position loaded from a session that is not on the dB grid snaps onto
    /// it on the first press instead of carrying the offset forever.
    #[test]
    fn fader_snaps_a_loaded_position_onto_the_grid() {
        let mut t = live_track();
        t.volume = 0.6234; // -4.1 dB, as if hand-edited into a .phos file
        t.adjust_volume(1);
        let db = t.volume_db().unwrap();
        assert!((db - db.round()).abs() < 0.01, "off the grid at {db:.3} dB");
    }

    /// Enter locks the fader so h/l edits it, on every strip — a send
    /// bus's return level, the master's volume and a group's included —
    /// and a group's pan and sends as a track's, where a bus has none.
    #[test]
    fn enter_locks_every_strips_fader() {
        let mut nav = NavState::new(initial_tracks()); // bus tracks only
        nav.enter();
        nav.move_right(); // Label -> Fx
        nav.move_right(); // Fx -> Volume
        assert_eq!(nav.track_element, TrackElement::Volume);
        nav.enter();
        assert!(nav.element_locked, "did not lock the fader on a bus track");
        nav.escape();
        // A return has a pan of its own now; the master has none.
        nav.track_element = TrackElement::Pan;
        nav.enter();
        assert!(nav.element_locked, "did not lock a return's pan");
        nav.escape();
        nav.track_cursor = 2;
        nav.track_element = TrackElement::Pan;
        nav.enter();
        assert!(!nav.element_locked, "locked a pan the master does not have");
        nav.track_cursor = 0;

        let mut group = TrackState::new("group 1", 0, false, TrackKind::Group, vec![]);
        group.handle = Some(std::sync::Arc::new(TrackHandle::new(1, TrackKind::Group)));
        nav.tracks.push(group);
        nav.track_cursor = nav.tracks.len() - 1;
        for element in [TrackElement::Volume, TrackElement::Pan, TrackElement::SendA, TrackElement::SendB] {
            nav.track_element = element;
            nav.enter();
            assert!(nav.element_locked, "did not lock a group's {element:?}");
            nav.escape();
        }
        nav.track_element = TrackElement::Volume;

        nav.tracks.push(live_track());
        nav.track_cursor = nav.tracks.len() - 1;
        nav.enter();
        assert!(nav.element_locked, "did not lock the fader on an instrument track");

        // Esc releases, leaving the element selected.
        nav.escape();
        assert!(!nav.element_locked);
        assert_eq!(nav.track_element, TrackElement::Volume);
    }

    /// The fader is undoable as a *gesture*: a ride of any length is one
    /// step, and `u` puts the fader back where the ride began. Mute is a
    /// step of its own. Solo and arm stay off the stack — solo is audition
    /// state, like a selection, and arm is the transport's business.
    #[test]
    fn a_fader_ride_is_one_undo_step_and_solo_is_none() {
        let mut nav = NavState::new(vec![live_track()]);
        let origin = nav.tracks[0].volume;
        assert!(!nav.undo_stack.can_undo());

        nav.adjust_volume(3);
        nav.adjust_volume(-1);
        nav.adjust_volume(-1);
        let step = nav.undo_stack.pop_undo().expect("the ride left no step");
        assert!(
            !nav.undo_stack.can_undo(),
            "three presses of one ride left more than one step"
        );
        let undo::StateSlice::TrackMix { volume, .. } = step.before else {
            panic!("wrong slice kind");
        };
        assert_eq!(volume, origin, "the step does not remember where the ride began");

        nav.toggle_mute();
        assert!(nav.undo_stack.can_undo(), "mute left no step");
        let _ = nav.undo_stack.pop_undo();

        nav.toggle_solo();
        nav.toggle_arm();
        assert!(
            !nav.undo_stack.can_undo(),
            "solo or arm pushed an undo entry; both are transient state"
        );
    }
}
