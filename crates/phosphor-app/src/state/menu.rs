//! Menu state — FxMenu, InstrumentModal, the preset browser and the
//! confirm modal. The space menu is `space_menu`, help is `help`, the text
//! field is `input_modal`, quantize is a `note_card`.

use std::borrow::Cow;

use crate::plugins::PluginId;

// ── FX System ──

/// The effects a player can put in an insert slot.
///
/// Only the ones that exist. The list used to carry a gate and a limiter
/// that were never built; a menu entry for a thing that does nothing is
/// worse than no entry, because the player spends the next minute wondering
/// what they did wrong. Both here now are real ones. The safety
/// limiter on the master is not in here: it is not a slot,
/// it cannot be moved, and framing it as an effect invites someone to try
/// to delete it.
///
/// Anything else — an installed plugin, or an effect a newer Phosphor wrote
/// into a session — is a [`FxType::Plugin`], named through the registry in
/// [`crate::plugins`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxType {
    Eq,
    Compressor,
    Tape,
    Delay,
    Reverb,
    VintageSampler,
    TimeProcessor,
    PitchShifter,
    Limiter,
    Vocoder,
    Filter,
    Saturator,
    Gate,
    Utility,
    Plugin(PluginId),
}

impl FxType {
    /// What the menu calls it.
    pub fn label(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Eq => "eq",
            Self::Compressor => "comp",
            Self::Tape => "tape",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
            Self::VintageSampler => "vintage sampler 1",
            Self::TimeProcessor => "time processor 1",
            Self::PitchShifter => "pitch shifter 1",
            Self::Limiter => "limiter",
            Self::Vocoder => "vocoder",
            Self::Filter => "filter",
            Self::Saturator => "saturator",
            Self::Gate => "gate",
            Self::Utility => "utility",
            Self::Plugin(id) => return Cow::Owned(crate::plugins::name(id)),
        })
    }

    /// Three characters, for a track strip that has no room for more — a bus
    /// carrying a reverb reads `rvb` rather than `snd a`.
    pub fn short(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Eq => "eq",
            Self::Compressor => "cmp",
            Self::Tape => "tap",
            Self::Delay => "dly",
            Self::Reverb => "rvb",
            Self::VintageSampler => "vs1",
            Self::TimeProcessor => "tp1",
            Self::PitchShifter => "pit",
            Self::Limiter => "lim",
            Self::Vocoder => "voc",
            Self::Filter => "flt",
            Self::Saturator => "sat",
            Self::Gate => "gat",
            Self::Utility => "utl",
            Self::Plugin(id) => {
                return Cow::Owned(crate::plugins::name(id).to_lowercase().chars().take(3).collect())
            }
        })
    }

    /// The stable name this effect is stored under in a session file.
    ///
    /// An identifier rather than a label: renaming a label is a cosmetic
    /// change, renaming this orphans every saved chain that contains one.
    /// For a built-in it is the same string the audio-thread effect answers
    /// to [`phosphor_core::fx::Effect::name`] with; a plugin is stored as
    /// `plugin` with a block of its own beside it, and an unknown effect as
    /// the name it was read under.
    pub fn key(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Eq => "eq",
            Self::Compressor => "comp",
            Self::Tape => "tape",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
            Self::VintageSampler => "vintage-sampler-1",
            Self::TimeProcessor => "time-processor-1",
            Self::PitchShifter => "pitch-shifter-1",
            Self::Limiter => "limiter",
            Self::Vocoder => "vocoder",
            Self::Filter => "filter",
            Self::Saturator => "saturator",
            Self::Gate => "gate",
            Self::Utility => "utility",
            Self::Plugin(id) => return Cow::Owned(crate::plugins::session::foreign_key(id)),
        })
    }

    /// The built-in effect stored under `key`.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.key() == key)
    }

    /// Where this effect belongs in a chain, low numbers first.
    ///
    /// The canonical order an engineer would build by hand: tone-shaping
    /// before dynamics before saturation before time. Adding an effect drops
    /// it at its canonical position among the slots that are already there —
    /// but nothing already in the chain is ever moved by it, because a chain
    /// the player arranged is a decision and not a mistake to be corrected.
    /// A plugin could be anything, so it goes on the end, which is where a
    /// player who has just picked one looks for it.
    ///
    /// The vintage sampler sits between the dynamics and the tape: it is the
    /// box a sound was sampled through, so it colours the source, and the
    /// tape glues what comes out. The time processor — chorus, flanging,
    /// doubling — comes after the colour and before time and space, where a
    /// modulation pedal sits on a board. The pitch shifter follows it and
    /// comes before the echoes, so a delay repeats the shifted note rather
    /// than shifting its own repeats. The limiter is the last thing an
    /// engineer puts on a chain, after any plugin: it holds the line for
    /// everything before it. The vocoder comes first of all: it makes the
    /// sound the rest of the chain shapes — the voice the EQ brightens and
    /// the ducker pumps — save the gate, which cleans the source before
    /// anything is made of it, as it sits first on a console's channel.
    /// The saturator follows the dynamics, as a drive
    /// pedal after a compressor does, and leads the sampled and taped
    /// colour. The filter comes after the colour, where a filter
    /// pedal sits: what it sweeps is the sound as it has been made, drive
    /// and tape included, before the modulation and the space. The
    /// utility is the last trim before the limiter, after any plugin: the
    /// gain staging and the image the limiter is handed. Ranks are only
    /// ever compared, never saved, so they renumber freely.
    pub fn canonical_rank(self) -> u8 {
        match self {
            Self::Gate => 0,
            Self::Vocoder => 1,
            Self::Eq => 2,
            Self::Compressor => 3,
            Self::Saturator => 4,
            Self::VintageSampler => 5,
            Self::Tape => 6,
            Self::Filter => 7,
            Self::TimeProcessor => 8,
            Self::PitchShifter => 9,
            Self::Delay => 10,
            Self::Reverb => 11,
            Self::Plugin(_) => 12,
            Self::Utility => 13,
            Self::Limiter => 14,
        }
    }

    /// The plugin in this slot, when it holds one.
    #[must_use]
    pub fn plugin(self) -> Option<PluginId> {
        match self {
            Self::Plugin(id) => Some(id),
            _ => None,
        }
    }

    /// The built-in effects, in menu order. The newest goes last, so the
    /// entries a hand already knows stay where it reaches for them.
    pub const ALL: &[FxType] = &[
        Self::Eq,
        Self::Compressor,
        Self::Tape,
        Self::Delay,
        Self::Reverb,
        Self::VintageSampler,
        Self::TimeProcessor,
        Self::PitchShifter,
        Self::Limiter,
        Self::Vocoder,
        Self::Filter,
        Self::Saturator,
        Self::Gate,
        Self::Utility,
    ];
}

/// The UI's copy of one effect in a chain.
///
/// A mirror, not the effect. The effect itself lives on the audio thread
/// inside an [`phosphor_core::fx::FxChain`]; this is what the screen is drawn
/// from and what a session is written from, and every edit to it goes to the
/// audio thread as a command. Two copies of the same state is a thing to be
/// suspicious of, and the alternative — reading the audio thread's chain to
/// draw a frame — is a lock in the callback.
///
/// `params` are in the effect's own units, decibels and hertz and
/// milliseconds, in the order the effect declares them.
#[derive(Debug, Clone)]
pub struct FxInstance {
    pub fx_type: FxType,
    /// Whether the slot's bypass switch is thrown. Bypassed is the exception,
    /// so the field reads the way the switch does.
    pub bypass: bool,
    pub params: Vec<f32>,
    /// The gain-reduction meter this slot's effect publishes to, when it has
    /// one — the compressor does, and nothing else does yet.
    ///
    /// A window onto the audio thread rather than state, exactly like a
    /// track's `TrackHandle`: the effect on the far side writes two atomics
    /// and the panel reads them. Attached when the effect is built, and
    /// re-attached whenever the chain is reinstalled, so a slot that has been
    /// copied, pasted or reloaded points at the effect that is actually in the
    /// signal path rather than at the one it was cloned from.
    pub gr: Option<std::sync::Arc<phosphor_core::fx::GrMeter>>,
    /// The band meter this slot's effect publishes to, when it is a filter
    /// bank with bands to show — the vocoder. A window like `gr`, attached
    /// the same way (see [`Meters`]).
    pub bands: Option<std::sync::Arc<phosphor_core::fx::BandMeter>>,
    /// A plugin's saved state, when this slot holds a plugin. `None` for the
    /// built-ins, whose `params` are the whole of them.
    pub plugin: Option<crate::plugins::PluginSlot>,
    /// The other track this slot's effect listens to, when it takes a key
    /// — the compressor's sidechain, the vocoder's voice. Each slot has its
    /// own, so it moves, copies and undoes with the slot. See
    /// [`crate::sidechain`].
    pub key: crate::sidechain::SlotKey,
}

/// Two slots are the same slot when they hold the same effect at the same
/// settings, keyed off the same track.
///
/// The meter is deliberately not part of it: it is a window onto the audio
/// thread, not state, and two chains that differ only in which running
/// compressor they are watching are the same chain as far as a session, an
/// undo step or a comparison is concerned.
impl PartialEq for FxInstance {
    fn eq(&self, other: &Self) -> bool {
        self.fx_type == other.fx_type
            && self.bypass == other.bypass
            && self.params == other.params
            && self.plugin == other.plugin
            && self.key == other.key
    }
}

/// The windows onto the audio thread a slot's effect publishes to: its
/// gain reduction and its bands. Taken from the effect that goes into the
/// signal path, never from a twin of it.
#[derive(Clone, Default)]
pub struct Meters {
    pub gr: Option<std::sync::Arc<phosphor_core::fx::GrMeter>>,
    pub bands: Option<std::sync::Arc<phosphor_core::fx::BandMeter>>,
}

impl Meters {
    #[must_use]
    pub fn of(effect: &dyn phosphor_core::fx::Effect) -> Self {
        Self { gr: effect.gr_meter(), bands: effect.band_meter() }
    }
}

impl FxInstance {
    #[must_use]
    pub fn new(fx_type: FxType, params: Vec<f32>) -> Self {
        Self { fx_type, bypass: false, params, gr: None, bands: None, plugin: None, key: crate::sidechain::SlotKey::default() }
    }

    /// Watch the meters of the effect in the signal path for this slot.
    pub fn watch(&mut self, meters: Meters) {
        self.gr = meters.gr;
        self.bands = meters.bands;
    }

    /// What the strip shows for this slot: `eq`, or `eq \u{00b7}` when it is
    /// bypassed.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.bypass
    }
}

/// FX menu state (opened when pressing Enter on fx button).
#[derive(Debug)]
pub struct FxMenu {
    pub open: bool,
    pub cursor: usize,
    /// The effect plugins, when the bottom row has been opened — see
    /// [`super::plugin_browser`].
    pub plugins: Option<super::PluginBrowser>,
    /// Whether the MIDI effects are listed: not on a strip with no notes
    /// to play them on — a return, the master — where every one of them
    /// could only be refused. See [`super::NavState::open_fx_menu`].
    pub midi: bool,
}

impl Default for FxMenu {
    fn default() -> Self { Self::new() }
}

impl FxMenu {
    pub fn new() -> Self {
        Self { open: false, cursor: 0, plugins: None, midi: true }
    }

    /// The MIDI effects the menu lists: all of them, or none.
    pub fn midi_count(&self) -> usize {
        if self.midi { super::MidiFxType::ALL.len() } else { 0 }
    }

    /// The built-in effects, the MIDI effects when listed, and the
    /// `plugins` row.
    pub fn item_count(&self) -> usize {
        FxType::ALL.len() + self.midi_count() + 1
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.item_count() { self.cursor += 1; }
    }
}

// ── Instrument Selection Modal ──

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InstrumentType {
    Synth,
    DrumRack,
    DX7,
    Jupiter8,
    Odyssey,
    Juno60,
    Juno106,
    Rhodes,
    Sampler,
    LittlePhatty,
    Prophet6,
    Teo5,
    /// The Hammond B-3 organ, with its Leslie.
    B3,
    /// The Yamaha CS-80: two synthesizers on every key.
    Cs80,
    /// Phosphor's own wavetable synth.
    Wavetable,
    /// The step sequencer. Not an instrument: it drives one.
    Sequencer,
    /// A hardware synth on a MIDI port: the track plays nothing itself and
    /// sends its notes out instead — see [`crate::midi_out`]. Never in
    /// [`InstrumentType::ALL`]: it has no sound or patches of its own, and
    /// is added from the browser's track family.
    External,
    /// The Dream Synth: the player's own banks of patches, each several
    /// sounds split and layered across the keys — see [`crate::dream`].
    /// Never in [`InstrumentType::ALL`]: its patches are the player's, not
    /// a factory set, and the add browser lists it by hand.
    Dream,
    /// An installed plugin, or an instrument a newer Phosphor wrote into a
    /// session — see [`crate::plugins`]. Never in [`InstrumentType::ALL`]:
    /// the list of what is installed is the scan's, not this build's.
    Plugin(PluginId),
}

impl InstrumentType {
    pub fn label(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Plugin(id) => return Cow::Owned(crate::plugins::name(id)),
            Self::Synth => "Phosphor Synth",
            Self::DrumRack => "Drum Rack",
            Self::DX7 => "DX7",
            Self::Jupiter8 => "Jupiter-8",
            Self::Odyssey => "Odyssey",
            Self::Juno60 => "Juno-60",
            Self::Juno106 => "Juno-106",
            Self::Rhodes => "Rhodes",
            Self::Sampler => "Sampler",
            Self::LittlePhatty => "Little Phatty",
            Self::Prophet6 => "Prophet-6",
            Self::Teo5 => "TEO-5",
            Self::B3 => "B3 Organ",
            Self::Cs80 => "CS-80",
            Self::Wavetable => "Wavetable",
            Self::Sequencer => "Step Sequencer",
            Self::External => "External synth",
            Self::Dream => "Dream Synth",
        })
    }

    /// The plugin in this slot, when it holds one.
    #[must_use]
    pub fn plugin(self) -> Option<PluginId> {
        match self {
            Self::Plugin(id) => Some(id),
            _ => None,
        }
    }

    /// Order is presentation only — safe to rearrange. Sessions and presets
    /// store an instrument by its key (`session::instrument_key`), never by
    /// position in this list, and every use of `ALL` in the workspace is
    /// iteration. Instruments stay grouped together and the sequencer stays
    /// last, because it is not an instrument: it drives one.
    pub const ALL: &[InstrumentType] = &[Self::Synth, Self::DrumRack, Self::DX7, Self::Jupiter8, Self::Odyssey, Self::Juno60, Self::Rhodes, Self::Sampler, Self::LittlePhatty, Self::Prophet6, Self::Teo5, Self::Juno106, Self::B3, Self::Cs80, Self::Wavetable, Self::Sequencer];

    /// Whether a sampler pad can be recorded from this — everything that
    /// makes a sound on its own.
    ///
    /// The sequencer drives an instrument rather than being one, and a
    /// sampler recording itself is a feedback loop wearing a menu entry:
    /// the pad being recorded would be playing into the take. A plugin is
    /// not offered either: recording one onto a pad would build it without
    /// the state the player gave it.
    #[must_use]
    pub const fn is_recordable_source(self) -> bool {
        !matches!(self, Self::Sequencer | Self::Sampler | Self::Plugin(_) | Self::External | Self::Dream)
    }

    /// Whether picking this from the add-track menu builds a step sequencer
    /// rather than an instrument.
    ///
    /// A sequencer track's `instrument_type` is its *child* — the thing in
    /// the plugin slot making the sound — so this entry never ends up stored
    /// on a track. It is a choice in a menu, and the track it produces is an
    /// ordinary instrument track with a pattern player in front of it.
    #[must_use]
    pub const fn is_sequencer(self) -> bool {
        matches!(self, Self::Sequencer)
    }
}

// ── Preset Browser Modal ──

/// The user-preset browser for the track under the cursor.
///
/// A modal rather than extra entries on the patch knob: the patch selector
/// stores a normalised fraction, so lengthening the bank it indexes would
/// remap every value already saved in a session. Browsing presets in their own
/// list moves nothing.
#[derive(Debug)]
pub struct PresetModal {
    pub open: bool,
    /// Whose bank this is. `None` until the modal is opened on a track.
    pub instrument: Option<InstrumentType>,
    /// The track the bank was opened for. Held so a load lands on that track
    /// even if something moved the cursor while the modal was up.
    pub track_idx: usize,
    pub cursor: usize,
    /// Preset names A to Z, read when the modal opened.
    pub entries: Vec<String>,
    /// What `/` has had typed, while it is narrowing the list.
    pub filter: Option<String>,
    /// The entries the filter lets through, by their place in `entries`:
    /// worked out when either changes, never while drawing.
    shown: Vec<usize>,
    /// Why the bank could not be read, when it could not.
    pub error: Option<String>,
    /// Name waiting on an overwrite or delete confirmation — a preset's, or
    /// a drum kit's when the question was about one.
    pub pending_name: String,
    /// The drum kits section, when the browser is open on a sampler: the
    /// player's own kits by name, in list order. `None` on every other
    /// instrument, which has no pads to make a kit from.
    pub kits: Option<Vec<String>>,
}

/// What a row of the preset browser is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetRow {
    /// "save the current panel".
    Save,
    /// A preset, by its place in [`PresetModal::entries`].
    Preset(usize),
    /// "save pads as a drum kit" — on a sampler only.
    SaveKit,
    /// A drum kit, by its place in the kits list.
    Kit(usize),
}

impl Default for PresetModal {
    fn default() -> Self { Self::new() }
}

impl PresetModal {
    /// Row 0 is always "save the current panel"; the presets follow it.
    pub const SAVE_ROW: usize = 0;

    pub fn new() -> Self {
        Self {
            open: false,
            instrument: None,
            track_idx: 0,
            cursor: 0,
            entries: Vec::new(),
            filter: None,
            shown: Vec::new(),
            error: None,
            pending_name: String::new(),
            kits: None,
        }
    }

    pub fn show(&mut self, instrument: InstrumentType, track_idx: usize, entries: Vec<String>) {
        self.open = true;
        self.instrument = Some(instrument);
        self.track_idx = track_idx;
        self.cursor = 0;
        self.filter = None;
        self.error = None;
        self.pending_name.clear();
        self.kits = None;
        self.set_entries(entries);
    }

    pub fn close(&mut self) {
        self.open = false;
        self.entries.clear();
        self.shown.clear();
        self.filter = None;
        self.error = None;
        self.pending_name.clear();
        self.cursor = 0;
        self.kits = None;
    }

    /// Rows in the list: the save row plus one per preset shown, then — on
    /// a sampler — the kit save row plus one per kit.
    pub fn item_count(&self) -> usize {
        self.shown.len() + 1 + self.kits.as_ref().map_or(0, |k| k.len() + 1)
    }

    /// How many presets the filter lets through.
    #[must_use]
    pub fn shown_count(&self) -> usize {
        self.shown.len()
    }

    /// What row `index` is.
    #[must_use]
    pub fn row_at(&self, index: usize) -> PresetRow {
        let presets = self.shown.len();
        match index {
            0 => PresetRow::Save,
            i if i <= presets => PresetRow::Preset(self.shown[i - 1]),
            i if i == presets + 1 => PresetRow::SaveKit,
            i => PresetRow::Kit(i - presets - 2),
        }
    }

    /// The row the preset called `name` is on, when the filter shows it.
    #[must_use]
    pub fn preset_row(&self, name: &str) -> Option<usize> {
        self.shown.iter().position(|&i| self.entries[i] == name).map(|at| at + 1)
    }

    /// `/`: start narrowing the list.
    pub fn start_filter(&mut self) {
        self.filter = Some(String::new());
        self.refilter();
    }

    /// A letter typed into the filter, or backspace (`None`). Backspace on
    /// an empty filter ends it.
    pub fn type_filter(&mut self, ch: Option<char>) {
        let Some(text) = self.filter.as_mut() else { return };
        match ch {
            Some(ch) if !ch.is_control() => text.push(ch),
            Some(_) => return,
            None => {
                if text.pop().is_none() {
                    self.filter = None;
                }
            }
        }
        self.refilter();
    }

    /// Esc in the filter: the whole list again, the cursor on the preset it
    /// was on.
    pub fn clear_filter(&mut self) {
        let was = self.selected_name().map(str::to_string);
        self.filter = None;
        self.refilter();
        if let Some(row) = was.and_then(|name| self.preset_row(&name)) {
            self.cursor = row;
        }
    }

    fn refilter(&mut self) {
        let wanted = self.filter.as_deref().map(str::to_lowercase).unwrap_or_default();
        self.shown = (0..self.entries.len()).filter(|&i| self.entries[i].to_lowercase().contains(&wanted)).collect();
        // Typing lands on the first match; the save row stays row 0.
        if self.filter.is_some() {
            self.cursor = usize::from(!self.shown.is_empty());
        }
        let max = self.item_count() - 1;
        if self.cursor > max {
            self.cursor = max;
        }
    }

    /// What the cursor is on.
    #[must_use]
    pub fn row(&self) -> PresetRow {
        self.row_at(self.cursor)
    }

    /// The row a kit sits on, for putting the cursor back on it after a
    /// save.
    #[must_use]
    pub fn kit_row(&self, name: &str) -> Option<usize> {
        let at = self.kits.as_ref()?.iter().position(|k| k == name)?;
        Some(self.shown.len() + 2 + at)
    }

    /// Name of the selected drum kit, or `None` when the cursor is not on
    /// one.
    pub fn selected_kit(&self) -> Option<&str> {
        match self.row() {
            PresetRow::Kit(i) => self.kits.as_ref()?.get(i).map(String::as_str),
            _ => None,
        }
    }

    /// Replace the kits list after a save or delete, keeping the cursor on
    /// something that exists.
    pub fn set_kits(&mut self, kits: Vec<String>) {
        self.kits = Some(kits);
        let max = self.item_count() - 1;
        if self.cursor > max { self.cursor = max; }
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.item_count() { self.cursor += 1; }
    }

    /// Name of the selected preset, or `None` off the presets.
    pub fn selected_name(&self) -> Option<&str> {
        match self.row() {
            PresetRow::Preset(i) => self.entries.get(i).map(String::as_str),
            _ => None,
        }
    }

    /// Replace the list after a save, a rename or a delete — A to Z, as
    /// [`crate::preset::PresetFile::sorted_names`] gives it — keeping the
    /// filter and the cursor on something that exists.
    pub fn set_entries(&mut self, entries: Vec<String>) {
        self.entries = entries;
        let keep = self.cursor;
        self.shown = (0..self.entries.len()).collect();
        if self.filter.is_some() {
            self.refilter();
        }
        self.cursor = keep.min(self.item_count() - 1);
    }
}

// ── Confirmation Modal ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    DeleteTrack,
    DeleteClip,
    DeletePreset,
    /// Taking an effect out of a chain. Undoable, but still asked about:
    /// a chain is work, and a `d` that lands one row off should have to say
    /// what it is about to take.
    DeleteFx,
    /// Pasting a MIDI effect onto a track that already holds one of its
    /// kind: the settings there would go. Undoable, but asked about — the
    /// settings are work.
    ReplaceMidiFx,
    /// Pasting a copied chain over a strip that has effects of its own:
    /// they would all go. Undoable, but asked about, for the same reason.
    ReplaceChain,
    /// Taking a sound off a pad. Asked about for the effect's reason and
    /// one of its own: a layer can be a take that took a performance to
    /// make, and `d` is one row away from the keys that walk the list.
    DeleteSamplerLayer,
    /// Taking a zone off the bed. Asked about for the layer's reason: a
    /// zone holds a whole sound, and the keys that walk the band are one
    /// row away from the one that removes it.
    DeleteSamplerZone,
    /// Saving over a preset name the bank already holds.
    OverwritePreset,
    /// Saving a sampler's pads over a drum kit of the same name.
    OverwriteKit,
    /// Deleting one of the player's drum kits. A file operation, like a
    /// preset's, so it cannot be undone — which is why it asks.
    DeleteKit,
    /// Taking a sound off the favourites list. A preference, not an edit
    /// to the song, so not an undo step — which is why it asks.
    RemoveFavourite,
    /// A Dream Synth question — a bank, patch or layer deleted, or the
    /// song's patch saved over the library's. What it is about waits in
    /// the panel (`dream_panel::Pending`).
    DreamAsk,
    /// Saving over a session file that is already in the folder. The picker
    /// stays up behind the question: `n` gives the name back to the player
    /// rather than the save back to the beginning.
    OverwriteSession,
    /// Opening a song over one that has changed since it was saved or
    /// opened: the changes would go with it.
    OpenOverChanges,
    /// Forgetting what a controller's knob or pad was taught. A preference
    /// rather than song data, so it is not on the undo stack — which is why
    /// it asks.
    ForgetMidiMapping,
    /// Taking an LFO off its control. Undoable, and asked about for an
    /// effect's reason: its shape is work.
    RemoveLfo,
    /// Exporting a song some of whose sounds did not load: their pads would
    /// be silent in the file.
    ExportMissingSounds,
    /// Exporting a song with external synths: they play on the far end of
    /// a cable, so the file has none of them.
    ExportExternal,
    /// An export about to replace a file already in the folder.
    OverwriteExport,
    /// A plugin crashed Phosphor while loading, last run: load it anyway?
    /// It is held back until the answer is yes.
    LoadCrashedPlugin,
    /// The last run did not exit — a plugin crashed it, or anything else
    /// did: go back to the newest saved version it kept?
    OpenCrashCopy,
    /// Going back to a saved version from Space+U's list or Space+O. The
    /// song as it is now is kept first.
    RestoreVersion,
    /// Taking a tempo change or a signature off the ruler. Undoable, but
    /// asked about for the effect's reason: `d` is one key from the ones
    /// that walk the row.
    DeleteRulerPoint,
    /// Pasting points onto the ruler where some are already.
    PasteRulerPoints,
    /// Stamping a copied section over music or another section.
    StampSection,
    /// Taking away a group that has effects on it: they go with it.
    Ungroup,
    /// An edit reaching a frozen track: unfreeze it first?
    Unfreeze,
    /// Esc while a freeze renders.
    CancelFreeze,
    /// `B`: the track replaced by its audio. Undoable, and asked about:
    /// the instrument and its effects go from the song with it.
    BounceInPlace,
    /// Esc while a bounce renders.
    CancelBounce,
    /// Quitting with changes made since the song was saved or opened.
    QuitOverChanges,
    /// Ctrl+C with nothing to copy: the key that used to quit at once now
    /// copies, so with nothing to copy it asks rather than surprises.
    Quit,
    /// Taking a circle out of the playground. Undoable, and asked about
    /// for an effect's reason: `d` is one key from the ones that walk the
    /// circles, and a circle playing stops with it.
    DeleteCircle,
    /// Taking a circle's link out of its chain. Undoable; asked about for
    /// the circle's reason — `d` deletes on the circles.
    Unlink,
    /// Deleting the return under the cursor, its effects and every send
    /// into it. Undoable — one `u` brings back all three — and asked about,
    /// because the question says how many tracks lose their reverb.
    DeleteReturn,
    /// Aiming the master's limiter at a loudness: a job that renders the
    /// song, so it asks before it starts. Its result undoes.
    AimLimiter,
    /// An aim that would take more limiting than sounds good: applied only
    /// on a yes.
    AimSquashed,
    /// Taking the points of an automation lane away — those in the brace,
    /// or the whole lane. Undoable, and asked about: a drawn curve is work,
    /// and one point goes with `d` without a word.
    ClearLanePoints,
    /// Taking a take out of a comp's stack, in the take lanes. Undoable,
    /// and asked about: a take is a performance, and the question says
    /// where the comp plays it.
    DeleteTake,
    /// A vocoder just put on a synth track, with nothing to sing into it:
    /// a voice track on input 1 added and keyed to it, or the armed audio
    /// track already there used. Either answer leaves the vocoder in; yes
    /// makes the two one undo step.
    VoiceTrack,
    /// An input chosen on the setup card at another rate than the output:
    /// use its device for the output too? A preference, kept for the next
    /// start, where both open at its rate.
    BothOnDevice,
    /// Before the first capture of the computer's sound on a Mac: the
    /// system is about to ask for Screen Recording — go on?
    ComputerAudio,
}

#[derive(Debug)]
pub struct ConfirmModal {
    pub open: bool,
    pub kind: ConfirmKind,
    pub message: String,
}

impl Default for ConfirmModal {
    fn default() -> Self { Self::new() }
}

impl ConfirmModal {
    pub fn new() -> Self {
        Self { open: false, kind: ConfirmKind::DeleteTrack, message: String::new() }
    }

    pub fn show(&mut self, kind: ConfirmKind, message: &str) {
        self.open = true;
        self.kind = kind;
        self.message = message.to_string();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.message.clear();
    }
}
