//! Menu state — SpaceMenu, FxMenu, InstrumentModal, FX types.

// ── FX System ──

/// The effects a player can put in an insert slot.
///
/// Five, and only the five that exist. The list used to carry a gate and a
/// limiter that were never built; a menu entry for a thing that does nothing
/// is worse than no entry, because the player spends the next minute
/// wondering what they did wrong. The safety limiter on the master is not in
/// here either: it is not a slot, it cannot be moved, and framing it as an
/// effect invites someone to try to delete it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FxType {
    Eq,
    Compressor,
    Tape,
    Delay,
    Reverb,
}

impl FxType {
    /// What the menu calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Compressor => "comp",
            Self::Tape => "tape",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
        }
    }

    /// Three characters, for a track strip that has no room for more — a bus
    /// carrying a reverb reads `rvb` rather than `snd a`.
    pub fn short(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Compressor => "cmp",
            Self::Tape => "tap",
            Self::Delay => "dly",
            Self::Reverb => "rvb",
        }
    }

    /// The stable name this effect is stored under in a session file.
    ///
    /// An identifier rather than a label: renaming a label is a cosmetic
    /// change, renaming this orphans every saved chain that contains one.
    /// It is the same string the audio-thread effect answers to
    /// [`phosphor_core::fx::Effect::name`] with.
    pub fn key(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Compressor => "comp",
            Self::Tape => "tape",
            Self::Delay => "delay",
            Self::Reverb => "reverb",
        }
    }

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
    pub fn canonical_rank(self) -> u8 {
        match self {
            Self::Eq => 1,
            Self::Compressor => 2,
            Self::Tape => 3,
            Self::Delay => 4,
            Self::Reverb => 5,
        }
    }

    pub const ALL: &[FxType] = &[
        Self::Eq,
        Self::Compressor,
        Self::Tape,
        Self::Delay,
        Self::Reverb,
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
}

/// Two slots are the same slot when they hold the same effect at the same
/// settings.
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
    }
}

impl FxInstance {
    #[must_use]
    pub fn new(fx_type: FxType, params: Vec<f32>) -> Self {
        Self { fx_type, bypass: false, params, gr: None }
    }

    /// The same slot, watching a meter.
    #[must_use]
    pub fn with_meter(
        mut self,
        meter: Option<std::sync::Arc<phosphor_core::fx::GrMeter>>,
    ) -> Self {
        self.gr = meter;
        self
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
}

impl Default for FxMenu {
    fn default() -> Self { Self::new() }
}

impl FxMenu {
    pub fn new() -> Self {
        Self { open: false, cursor: 0 }
    }

    pub fn item_count(&self) -> usize {
        FxType::ALL.len() + super::MidiFxType::ALL.len()
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.item_count() { self.cursor += 1; }
    }
}

// ── Instrument Selection Modal ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstrumentType {
    Synth,
    DrumRack,
    DX7,
    Jupiter8,
    Odyssey,
    Juno60,
    Rhodes,
    Sampler,
    LittlePhatty,
    Prophet6,
    Teo5,
    /// The step sequencer. Not an instrument: it drives one.
    Sequencer,
}

impl InstrumentType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Synth => "Phosphor Synth",
            Self::DrumRack => "Drum Rack",
            Self::DX7 => "DX7",
            Self::Jupiter8 => "Jupiter-8",
            Self::Odyssey => "Odyssey",
            Self::Juno60 => "Juno-60",
            Self::Rhodes => "Rhodes",
            Self::Sampler => "Sampler",
            Self::LittlePhatty => "Little Phatty",
            Self::Prophet6 => "Prophet-6",
            Self::Teo5 => "TEO-5",
            Self::Sequencer => "Step Sequencer",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Synth => "polyphonic subtractive synthesizer",
            Self::DrumRack => "drum machine with sample pads",
            Self::DX7 => "6-operator FM synthesizer",
            Self::Jupiter8 => "dual-VCO analog poly synthesizer",
            Self::Odyssey => "duophonic synth with 3 filter types",
            Self::Juno60 => "single-DCO poly with BBD chorus",
            Self::Rhodes => "modelled tine electric piano",
            Self::Sampler => "sample-based instrument",
            Self::LittlePhatty => "monophonic Moog with morphing waves",
            Self::Prophet6 => "six-voice analog poly with poly mod",
            Self::Teo5 => "five-voice analog with the SEM filter",
            Self::Sequencer => "pattern sequencer driving any instrument",
        }
    }

    /// Order is presentation only — safe to rearrange. Sessions and presets
    /// store an instrument by its key (`session::instrument_key`), never by
    /// position in this list, and every use of `ALL` in the workspace is
    /// iteration. Instruments stay grouped together and the sequencer stays
    /// last, because it is not an instrument: it drives one.
    pub const ALL: &[InstrumentType] = &[Self::Synth, Self::DrumRack, Self::DX7, Self::Jupiter8, Self::Odyssey, Self::Juno60, Self::Rhodes, Self::Sampler, Self::LittlePhatty, Self::Prophet6, Self::Teo5, Self::Sequencer];

    /// Whether a sampler pad can be recorded from this — everything that
    /// makes a sound on its own.
    ///
    /// The sequencer drives an instrument rather than being one, and a
    /// sampler recording itself is a feedback loop wearing a menu entry:
    /// the pad being recorded would be playing into the take.
    #[must_use]
    pub const fn is_recordable_source(self) -> bool {
        !matches!(self, Self::Sequencer | Self::Sampler)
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

/// What the instrument menu's answer is for.
///
/// One menu, two jobs, and the difference is in the type rather than in a
/// second modal that would drift out of step with the first: the list of
/// instruments, the way it is drawn and every key in it are the same, and
/// only what happens on Enter is different.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InstrumentPick {
    /// Space+a: the choice makes a track.
    #[default]
    NewTrack,
    /// `i` on a sampler pad: the choice is played live on the track and
    /// recorded onto the pad.
    PadSource { track_idx: usize, pad: usize },
}

#[derive(Debug, Default)]
pub struct InstrumentModal {
    pub open: bool,
    pub cursor: usize,
    /// What the answer is for. Reset by whichever door opened the menu, so
    /// a cancelled pad pick cannot leave the next Space+a building a track
    /// out of a pad's answer.
    pub target: InstrumentPick,
    /// What the pad already remembers being recorded from, when it
    /// remembers anything.
    ///
    /// The cursor starts on it, which it always did — and now the menu says
    /// so as well, on the title and beside the row. A list that silently
    /// opens one row down is a list that looks like it opened at the top and
    /// scrolled for no reason; the marker is what turns that into "this is
    /// where you were".
    pub remembered: Option<InstrumentType>,
}

impl InstrumentModal {
    pub fn new() -> Self {
        Self::default()
    }

    /// Open for a new track — the whole list, from the top.
    pub fn open_for_track(&mut self) {
        self.open = true;
        self.cursor = 0;
        self.target = InstrumentPick::NewTrack;
        self.remembered = None;
    }

    /// Open to choose what a pad is recorded from, standing on `current`
    /// when the pad already remembers one: picking the same instrument
    /// again is the common case, and it should cost one Enter.
    pub fn open_for_pad(
        &mut self,
        track_idx: usize,
        pad: usize,
        current: Option<InstrumentType>,
    ) {
        self.open = true;
        self.target = InstrumentPick::PadSource { track_idx, pad };
        self.remembered = current;
        self.cursor = current
            .and_then(|want| self.items().iter().position(|&i| i == want))
            .unwrap_or(0);
    }

    /// Whether this row is the one the pad already remembers.
    #[must_use]
    pub fn is_remembered(&self, instrument: InstrumentType) -> bool {
        matches!(self.target, InstrumentPick::PadSource { .. })
            && self.remembered == Some(instrument)
    }

    /// The instruments this menu is offering. A pad's source list leaves
    /// out the two entries that cannot be recorded from — see
    /// [`InstrumentType::is_recordable_source`] — rather than offering
    /// them and refusing afterwards.
    pub fn items(&self) -> Vec<InstrumentType> {
        match self.target {
            InstrumentPick::NewTrack => InstrumentType::ALL.to_vec(),
            InstrumentPick::PadSource { .. } => InstrumentType::ALL
                .iter()
                .copied()
                .filter(|i| i.is_recordable_source())
                .collect(),
        }
    }

    /// What the title bar of the menu says it is for.
    ///
    /// Lowercase already, rather than lowercased by whatever draws it: a pad
    /// is called `C4` and not `c4`, and a title that was flattened on the way
    /// to the screen could not say both.
    pub fn title(&self) -> String {
        match self.target {
            InstrumentPick::NewTrack => "add instrument".to_string(),
            // A pad that remembers says which pad and what it remembers.
            // Opening a menu already standing on a row is a question the
            // title can answer before the player wonders about it.
            InstrumentPick::PadSource { pad, .. } => match self.remembered {
                Some(instrument) => format!(
                    "source for {} \u{00b7} now: {}",
                    crate::sampler::SamplerState::pad_label(pad),
                    instrument.label().to_lowercase(),
                ),
                None => "record this pad from".to_string(),
            },
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.items().len() { self.cursor += 1; }
    }

    pub fn selected(&self) -> InstrumentType {
        let items = self.items();
        items[self.cursor.min(items.len() - 1)]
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
    /// Preset names in bank order, read when the modal opened.
    pub entries: Vec<String>,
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
    /// A preset, by its place in the bank.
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
        self.entries = entries;
        self.error = None;
        self.pending_name.clear();
        self.kits = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.entries.clear();
        self.error = None;
        self.pending_name.clear();
        self.cursor = 0;
        self.kits = None;
    }

    /// Rows in the list: the save row plus one per preset, then — on a
    /// sampler — the kit save row plus one per kit.
    pub fn item_count(&self) -> usize {
        self.entries.len() + 1 + self.kits.as_ref().map_or(0, |k| k.len() + 1)
    }

    /// What row `index` is.
    #[must_use]
    pub fn row_at(&self, index: usize) -> PresetRow {
        let presets = self.entries.len();
        match index {
            0 => PresetRow::Save,
            i if i <= presets => PresetRow::Preset(i - 1),
            i if i == presets + 1 => PresetRow::SaveKit,
            i => PresetRow::Kit(i - presets - 2),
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
        Some(self.entries.len() + 2 + at)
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

    /// Index into the bank for the selected row, or `None` on the save row.
    pub fn selected_preset(&self) -> Option<usize> {
        self.cursor.checked_sub(1).filter(|i| *i < self.entries.len())
    }

    /// Name of the selected preset, or `None` on the save row.
    pub fn selected_name(&self) -> Option<&str> {
        self.selected_preset().map(|i| self.entries[i].as_str())
    }

    /// Replace the list after a save or delete, keeping the cursor on
    /// something that exists.
    pub fn set_entries(&mut self, entries: Vec<String>) {
        self.entries = entries;
        let max = self.item_count() - 1;
        if self.cursor > max { self.cursor = max; }
    }
}

// ── Space Menu ──

/// Actions that can be triggered from the space menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceAction {
    PlayPause,
    /// Stop and return the playhead to the top of the song.
    Stop,
    ToggleRecord,
    ToggleLoop,
    ToggleMetronome,
    Panic,
    Save,
    Open,
    AddInstrument,
    Delete,
    CycleTheme,
    NewTrack,
    EditMode,
    Quantize,
    Presets,
    /// The practice room.
    Fingers,
    /// The list of what the player's controllers have been taught.
    MidiMap,
    /// The export panel: the song as an audio file.
    Export,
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
    /// Saving over a session file that is already in the folder. The picker
    /// stays up behind the question: `n` gives the name back to the player
    /// rather than the save back to the beginning.
    OverwriteSession,
    /// Forgetting what a controller's knob or pad was taught. A preference
    /// rather than song data, so it is not on the undo stack — which is why
    /// it asks.
    ForgetMidiMapping,
    /// Exporting a song some of whose sounds did not load: their pads would
    /// be silent in the file.
    ExportMissingSounds,
    /// An export about to replace a file already in the folder.
    OverwriteExport,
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

// ── Input Modal (for file path entry) ──

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputModalKind {
    SaveAs,
    Open,
    /// Naming a user preset from the preset browser.
    PresetName,
    /// Naming a drum kit made from a sampler's pads.
    KitName,
    /// Renaming the track under the cursor.
    RenameTrack,
    /// Naming the progression in the progression editor.
    ProgressionName,
    /// A sample file to put on the sampler's current pad.
    SamplePath,
    /// A recording to open in the chop screen.
    ChopPath,
}

#[derive(Debug)]
pub struct InputModal {
    pub open: bool,
    pub kind: InputModalKind,
    pub buffer: String,
    pub cursor: usize,
    /// The name Enter uses when nothing has been typed after the directory.
    ///
    /// Shown dim, after the cursor, rather than sitting in the field: a
    /// prompt that opens with `sessions/untitled.phos` already in it and the
    /// cursor at the end means every character typed lands *after* the
    /// extension. A player typing the name of their song got
    /// `sessions/untitled.phosneon_causeway`, and the file that appeared was
    /// called untitled.
    placeholder: String,
    /// The folder the answer will be written into, drawn dim under the
    /// field.
    ///
    /// The save prompt asks for a name rather than a path now, so the
    /// folder is no longer in the field where a player could read it — and
    /// a prompt that writes a file somewhere it never named is how a save
    /// goes missing. Empty on every prompt that is not about a file.
    hint: String,
}

impl Default for InputModal {
    fn default() -> Self { Self::new() }
}

impl InputModal {
    pub fn new() -> Self {
        Self {
            open: false,
            kind: InputModalKind::SaveAs,
            buffer: String::new(),
            cursor: 0,
            placeholder: String::new(),
            hint: String::new(),
        }
    }

    /// Ask for a name to save under.
    ///
    /// The escape hatch behind the save picker rather than the front door:
    /// `/` in that picker opens this, for the folders and the paths a list
    /// cannot reach. A name, not a path — the field is empty and the folder
    /// it will be written into is named under it; see
    /// [`crate::paths::sessions_home`] for which folder that is by default
    /// and [`crate::paths::save_target`] for the joining.
    ///
    /// A path typed here is still honoured exactly as typed, so `ideas/jam`
    /// keeps meaning what it always did.
    ///
    /// `default_name` is what Enter falls back to on an untouched prompt,
    /// and is shown dim where the name would go — a suggestion rather than
    /// text to delete. `folder` is where the name will be written, which
    /// the caller supplies rather than this looking it up: the save and the
    /// prompt have to name the same folder, and two lookups are two answers
    /// waiting to differ.
    pub fn open_save(&mut self, default_name: &str, folder: &str) {
        self.open = true;
        self.kind = InputModalKind::SaveAs;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder = default_name.to_string();
        self.hint = folder.to_string();
    }

    /// [`Self::open_save`] with `typed` already in the field.
    ///
    /// `/` in the save picker can be pressed with a name half typed, and a
    /// road out that silently drops what was typed is a road nobody takes
    /// twice. The suggestion goes with it: there is nothing to suggest once
    /// there is a name in the field.
    pub fn open_save_typed(&mut self, typed: &str, folder: &str) {
        self.open_save("untitled.phos", folder);
        if !typed.is_empty() {
            self.buffer = typed.to_string();
            self.cursor = self.len_chars();
        }
    }

    /// Ask for a path to open, typed out, starting on the sessions home.
    ///
    /// The escape hatch behind the picker rather than the front door: `/`
    /// in the picker opens this, for the paths a list cannot reach. The
    /// folder is in the field rather than under it, because here it is
    /// something to edit. A relative path typed here is also looked for
    /// under the application directory, so the way a checkout spells a
    /// session keeps working from anywhere. See
    /// [`crate::paths::find_session`].
    pub fn open_load(&mut self) {
        self.open_load_in(&crate::paths::session_prompt_dir());
    }

    /// [`Self::open_load`] starting on `folder` — the one the picker was
    /// showing, so that `/` continues the walk rather than undoing it.
    pub fn open_load_in(&mut self, folder: &str) {
        self.open = true;
        self.kind = InputModalKind::Open;
        self.buffer = folder.to_string();
        if !self.buffer.is_empty() && !self.buffer.ends_with(std::path::MAIN_SEPARATOR) {
            self.buffer.push(std::path::MAIN_SEPARATOR);
        }
        self.cursor = self.len_chars();
        self.placeholder.clear();
        self.hint.clear();
    }

    /// Name a user preset. Starts empty rather than on a suggestion, because
    /// a suggestion the player accepts by reflex is how a bank fills up with
    /// eight sounds called "juno".
    pub fn open_preset_name(&mut self) {
        self.open_named(InputModalKind::PresetName, "");
    }

    /// Rename a track. Starts empty with the current name as the dim
    /// fallback, so Enter on an untouched prompt changes nothing and the
    /// first key pressed is the first letter of the new name.
    pub fn open_rename(&mut self, current: &str) {
        self.open_named(InputModalKind::RenameTrack, current);
    }

    /// A generic named prompt: empty field, `current` as the dim fallback.
    pub fn open_named(&mut self, kind: InputModalKind, current: &str) {
        self.open = true;
        self.kind = kind;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder = current.to_string();
        self.hint.clear();
    }

    /// How many characters are in the field.
    ///
    /// The cursor counts characters, not bytes. It has to: it is drawn as a
    /// column on a screen and moved by an arrow key, both of which are
    /// character-shaped. `String` is indexed in bytes, so every method here
    /// converts — and the ones that did not used to panic the whole
    /// application the first time an accented letter was typed into a
    /// filename, which is a perfectly ordinary thing to do.
    fn len_chars(&self) -> usize {
        self.buffer.chars().count()
    }

    /// The byte offset of character `index`, or the end of the string.
    fn byte_at(&self, index: usize) -> usize {
        self.buffer
            .char_indices()
            .nth(index)
            .map_or(self.buffer.len(), |(offset, _)| offset)
    }

    pub fn type_char(&mut self, ch: char) {
        let at = self.byte_at(self.cursor);
        self.buffer.insert(at, ch);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let at = self.byte_at(self.cursor);
            self.buffer.remove(at);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.len_chars() {
            let at = self.byte_at(self.cursor);
            self.buffer.remove(at);
        }
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 { self.cursor -= 1; }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.len_chars() { self.cursor += 1; }
    }

    pub fn move_home(&mut self) {
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.cursor = self.len_chars();
    }

    pub fn close(&mut self) {
        self.open = false;
        self.buffer.clear();
        self.cursor = 0;
        self.placeholder.clear();
        self.hint.clear();
    }

    pub fn value(&self) -> &str {
        &self.buffer
    }

    /// The folder this answer goes into, for the line under the field, or
    /// nothing when the prompt is not about a file.
    #[must_use]
    pub fn hint(&self) -> &str {
        &self.hint
    }

    /// Whether the field names a file yet, or is still just a directory.
    fn names_a_file(&self) -> bool {
        !self
            .buffer
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .is_empty()
    }

    /// The dim suggestion drawn where the name would go, or nothing once
    /// there is a name there.
    #[must_use]
    pub fn placeholder(&self) -> &str {
        if self.placeholder.is_empty() || self.names_a_file() {
            ""
        } else {
            &self.placeholder
        }
    }

    /// What Enter means: exactly what was typed, or the suggestion when
    /// nothing was typed after the directory.
    ///
    /// The distinction matters because the two used to be the same string in
    /// the field, and "what was typed" then included a filename the player
    /// never chose.
    #[must_use]
    pub fn resolved(&self) -> String {
        if self.names_a_file() {
            self.buffer.clone()
        } else {
            format!("{}{}", self.buffer, self.placeholder)
        }
    }
}

/// The space menu: press Space to open, Space again to close.
/// Shows all Space+key shortcuts, actions, and help topics.
#[derive(Debug)]
pub struct SpaceMenu {
    pub open: bool,
    pub cursor: usize,
    /// Which section is active.
    pub section: SpaceMenuSection,
    /// The help topic whose card is open, if one is.
    ///
    /// The list used to be the whole of it: Enter resolved a row by looking
    /// up its shortcut key, help topics have no shortcut, and so pressing
    /// Enter on one did nothing at all. This is what Enter opens.
    pub topic: Option<usize>,
    /// First line of that card on the screen.
    pub scroll: usize,
    /// How many of its lines fit, set from the terminal each frame so that
    /// scrolling stops where the drawing does.
    pub page_rows: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceMenuSection {
    /// Main shortcuts list.
    Actions,
    /// Help topics.
    Help,
}

impl Default for SpaceMenu {
    fn default() -> Self { Self::new() }
}

impl SpaceMenu {
    pub fn new() -> Self {
        Self {
            open: false,
            cursor: 0,
            section: SpaceMenuSection::Actions,
            topic: None,
            scroll: 0,
            page_rows: 12,
        }
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.cursor = 0;
            self.section = SpaceMenuSection::Actions;
        }
        self.close_topic();
    }

    pub fn move_up(&mut self) {
        if self.topic.is_some() {
            self.scroll_body(-1);
        } else if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    pub fn move_down(&mut self) {
        if self.topic.is_some() {
            self.scroll_body(1);
            return;
        }
        let max = self.item_count();
        if self.cursor + 1 < max { self.cursor += 1; }
    }

    pub fn switch_section(&mut self) {
        if self.topic.is_some() {
            return;
        }
        self.section = match self.section {
            SpaceMenuSection::Actions => SpaceMenuSection::Help,
            SpaceMenuSection::Help => SpaceMenuSection::Actions,
        };
        self.cursor = 0;
    }

    // ── The help card ──

    /// Open the topic under the cursor. Only the help section has any.
    pub fn open_topic(&mut self) {
        if self.section != SpaceMenuSection::Help {
            return;
        }
        if self.cursor < HELP_TOPICS.len() {
            self.topic = Some(self.cursor);
            self.scroll = 0;
        }
    }

    /// Shut the card, answering whether one was open — which is what tells
    /// Esc whether it has closed the card or should close the menu.
    pub fn close_topic(&mut self) -> bool {
        self.scroll = 0;
        self.topic.take().is_some()
    }

    /// The topic being read, if any.
    #[must_use]
    pub fn open_help(&self) -> Option<&'static HelpTopic> {
        HELP_TOPICS.get(self.topic?)
    }

    /// How much of the card is off the bottom of the screen.
    #[must_use]
    pub fn scroll_max(&self) -> usize {
        self.open_help()
            .map_or(0, |topic| topic.body.len().saturating_sub(self.page_rows.max(1)))
    }

    /// Move the card under the window, stopping at both ends: a page of text
    /// that scrolls past its own last line reads as a page that has been
    /// lost.
    pub fn scroll_body(&mut self, delta: i32) {
        let max = self.scroll_max();
        self.scroll = (self.scroll as i32 + delta).clamp(0, max as i32) as usize;
    }

    /// Told the terminal's height each frame, so that "the bottom" means the
    /// same thing to the keys and to the drawing.
    pub fn set_terminal_rows(&mut self, rows: u16) {
        let body = self.open_help().map_or(0, |topic| topic.body.len());
        self.page_rows = help_page_rows(rows, body).max(1);
        let max = self.scroll_max();
        self.scroll = self.scroll.min(max);
    }

    fn item_count(&self) -> usize {
        match self.section {
            SpaceMenuSection::Actions => SPACE_ACTIONS.len(),
            SpaceMenuSection::Help => HELP_TOPICS.len(),
        }
    }
}

/// Space menu action entries: (key, label, description).
pub const SPACE_ACTIONS: &[(&str, &str, &str)] = &[
    ("spc+1", "transport", "focus transport controls"),
    ("spc+2", "tracks",    "focus the tracks panel"),
    ("spc+3", "clip view", "focus clip / piano roll panel"),
    ("spc+p", "play/pause","toggle transport playback"),
    ("spc+0", "stop",      "stop and return to bar 1"),
    ("spc+r", "record",    "toggle global recording"),
    ("spc+l", "loop",      "edit loop region"),
    ("spc+m", "metronome", "toggle click track"),
    ("spc+!", "panic",     "kill all sound immediately"),
    ("spc+a", "add instr", "add instrument track"),
    ("spc+s", "save",      "save project"),
    ("spc+o", "open",      "open project"),
    ("spc+d", "delete",    "delete selected track/clip"),
    ("spc+e", "edit mode", "note-level piano roll editing"),
    ("spc+q", "quantize",  "snap notes to grid"),
    ("spc+w", "presets",   "save / load instrument presets"),
    ("spc+v", "vibe",      "cycle color theme"),
    ("spc+f", "fingers",   "practice room: technique drills"),
    ("spc+c", "midi map",  "what your controller's knobs do"),
    ("spc+b", "export",    "the song as a wav or mp3 file"),
    ("spc+h", "help",      "open help topics"),
];

// ── Quantize Modal ──

use super::clip_view::GridResolution;

#[derive(Debug)]
pub struct QuantizeModal {
    pub open: bool,
    pub grid: GridResolution,
    pub strength: u8,
    pub cursor: usize,
}

impl Default for QuantizeModal {
    fn default() -> Self { Self::new() }
}

impl QuantizeModal {
    pub fn new() -> Self {
        Self { open: false, grid: GridResolution::Eighth, strength: 100, cursor: 0 }
    }
    pub fn open_with(&mut self, grid: GridResolution) {
        self.open = true;
        self.grid = grid;
        self.strength = 100;
        self.cursor = 0;
    }
    pub fn close(&mut self) { self.open = false; }
    pub fn move_up(&mut self) { if self.cursor > 0 { self.cursor -= 1; } }
    pub fn move_down(&mut self) { if self.cursor < 2 { self.cursor += 1; } }
    pub fn adjust(&mut self, direction: i32) {
        match self.cursor {
            0 => { if direction > 0 { self.grid = self.grid.next(); } else { self.grid = self.grid.prev(); } }
            1 => { self.strength = (self.strength as i32 + direction * 25).clamp(25, 100) as u8; }
            _ => {}
        }
    }
}

// ── Help ──

/// One line of a help topic.
///
/// A reference card rather than prose: most of a topic is key-and-action
/// pairs, and the few sentences that are worth writing are the ones a key
/// table cannot say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpLine {
    /// A section inside the topic.
    Heading(&'static str),
    /// A key, and what it does.
    Key(&'static str, &'static str),
    /// A sentence.
    Note(&'static str),
    /// A blank line.
    Gap,
}

/// A help topic: what it is called, what it covers, and the card itself.
#[derive(Debug, Clone, Copy)]
pub struct HelpTopic {
    pub title: &'static str,
    pub summary: &'static str,
    pub body: &'static [HelpLine],
}

use HelpLine::{Gap, Heading, Key, Note};

/// The help topics, in the order the list shows them.
///
/// Every binding here is one that exists. They were read off the key
/// handlers, the bottom bar's own hint tables and the manual in the README
/// rather than remembered, because a help page that is confidently wrong
/// costs more than no help page at all — which is what this was: nine
/// summaries with nothing behind them and an Enter key that did nothing.
pub const HELP_TOPICS: &[HelpTopic] = &[
    HelpTopic {
        title: "navigation",
        summary: "panes, tabs, and getting back out",
        body: &[
            Heading("panes"),
            Key("spc+1 / 2 / 3", "transport \u{00B7} tracks \u{00B7} clip view"),
            Key("tab", "next pane, or next tab inside the clip view"),
            Key("shift+tab", "previous pane"),
            Key("esc", "back one level: release, deselect, leave the pane"),
            Gap,
            Heading("inside a pane"),
            Key("j / k", "up and down: tracks, notes, parameters, rows"),
            Key("h / l", "left and right: elements, steps, values"),
            Key("enter", "open or lock what the cursor is on"),
            Key("q", "quit, from the tracks and transport panes"),
            Gap,
            Note("The bottom bar always lists the keys that are live"),
            Note("where the cursor is standing."),
        ],
    },
    HelpTopic {
        title: "transport",
        summary: "play, stop, record, loop, tempo",
        body: &[
            Heading("from anywhere"),
            Key("spc+p", "play / pause"),
            Key("spc+0", "stop, and return the playhead to bar 1"),
            Key("spc+r", "arm recording (record onto armed tracks)"),
            Key("spc+m", "metronome on / off"),
            Key("spc+l", "loop region editor"),
            Key("spc+!", "panic \u{2014} kill every sounding note"),
            Key("+ / -", "tempo, one BPM at a time"),
            Gap,
            Heading("transport pane (spc+1)"),
            Key("h / l", "bpm, record, loop, met, count, take"),
            Key("enter", "bpm: hold it \u{00b7} the switches: toggle"),
            Key("enter on take", "overdub \u{2194} re-record"),
            Note("Overdub layers each pass; re-record clears the loop"),
            Note("range first (one undo step brings it back)."),
            Key("esc", "release"),
            Gap,
            Heading("count-in"),
            Key("enter on count", "off \u{2192} 1 bar \u{2192} 2 bars"),
            Note("With count-in set, record armed (spc+r) and play"),
            Note("pressed \u{2014} all three \u{2014} the bars click down first."),
            Note("R counts in too. Any transport key backs out."),
            Gap,
            Heading("loop editor"),
            Key("h / l", "move the loop start"),
            Key("H / L", "move the loop end"),
            Key("g", "marker grid: bar \u{00b7} beat \u{00b7} 1/8 \u{00b7} 1/16 \u{00b7} 1/32"),
            Key("j / k", "slide the whole brace \u{00b7} J/K leap by its length"),
            Key("c", "brace a clip on this track, any size"),
            Key("a", "brace the whole song"),
            Key("z", "zoom the lanes to fit the brace"),
            Key("8L, 4p\u{2026}", "a number first repeats the next key"),
            Key("enter", "loop on / off"),
            Key("esc", "done"),
            Gap,
            Heading("the brace as scissors"),
            Key("y", "lift what's between the markers \u{2014} every track"),
            Key("x", "lift and remove \u{00b7} one undo puts it all back"),
            Key("p", "stamp it at the brace \u{2014} clears what is"),
            Note("under the stamp, like a tape drop \u{2014} then"),
            Note("leapfrogs, so p p p lays copies back to back."),
            Key("P", "layer it instead: what is there stays"),
            Note("Chop a quarter-bar on the 1/16 grid and type 4p:"),
            Note("four copies, one undo. That is the whole gesture."),
            Gap,
            Heading("while recording"),
            Key("u", "scrap what you just played, keep rolling"),
            Note("Each pass round the loop is a take; u peels the"),
            Note("newest layer \u{2014} the pass under your fingers first,"),
            Note("then committed takes, one per press. ctrl+r puts a"),
            Note("peeled take back. The transport never stops. The top"),
            Note("bar counts the passes; R while playing punches in"),
            Note("where the music is, no rewind. Rec quant in the roll's"),
            Note("settings snaps takes to a grid as they land, and the"),
            Note("sustain pedal becomes real note length at commit."),
            Gap,
            Note("The mod wheel, pitch bend and aftertouch are"),
            Note("recorded with the notes and play back with them."),
            Note("X in the piano roll clears a clip's controller data."),
            Gap,
            Heading("automation lane"),
            Key("A", "open the lane \u{00b7} A again hands keys back"),
            Key("k / j", "draw the value up / down at the cursor"),
            Key("K / J", "the same, in bigger steps"),
            Key("h / l", "walk columns \u{00b7} the value carries along"),
            Key("[ / ]", "the controller the lane shows"),
            Key("r", "ramp: a straight line back to the last point"),
            Key("d", "clear the point under the cursor"),
            Note("An empty clip offers mod, bend and aftertouch to"),
            Note("draw from scratch; a recorded sweep opens on its own."),
        ],
    },
    HelpTopic {
        title: "tracks",
        summary: "add, arm, mute, solo, fader, fx",
        body: &[
            Heading("the list"),
            Key("j / k", "move between tracks"),
            Key("enter", "select the track \u{2014} its instrument panel opens"),
            Key("h / l", "move between fx, fader, mute, solo, arm, clips"),
            Key("spc+a", "add an instrument track"),
            Key("spc+d", "delete the selected track or clip"),
            Gap,
            Heading("switches"),
            Key("m / s", "mute / solo"),
            Key("r", "arm for recording"),
            Key("R", "loop record"),
            Note("An armed dot draws dim until its track is selected:"),
            Note("MIDI records onto one track at a time, the selected one."),
            Gap,
            Heading("the lanes"),
            Key("z / Z", "zoom in / out: 1 to 128 bars across"),
            Key("[ / ]", "scroll back / on by half a screen"),
            Note("The lanes follow the clip you are on, the loop brace"),
            Note("and the playhead, and each clip shows its notes."),
            Gap,
            Heading("the track itself"),
            Key("D", "duplicate it \u{2014} instrument, panel, fx, clips"),
            Key("n on the label", "rename it"),
            Gap,
            Heading("the fader"),
            Key("enter", "hold it (on the dB reading)"),
            Key("h / l", "down and up, one dB a press"),
            Key("esc", "let go"),
            Gap,
            Heading("track fx"),
            Key("enter", "on the fx cell: choose an effect to add"),
            Key("j / k", "walk the chain in the [trk fx] tab"),
            Gap,
            Heading("midi fx (chord and arp)"),
            Note("The add menu's \u{00b7}midi entries run on the notes,"),
            Note("before the instrument, live and on playback both."),
            Note("Recording still stores the keys you pressed."),
            Gap,
            Note("chord: below the split (C4), one key plays that"),
            Note("scale degree's whole chord \u{2014} 7ths, 9ths, lush \u{2014}"),
            Note("voiced to walk, not leap. Above it: melody \u{2014}"),
            Note("notes at or over the split pass through untouched."),
            Note("Knobs are live: a sounding chord re-voices as you"),
            Note("turn \u{2014} common tones hold, changed tones move."),
            Note("mode \u{201c}prog\u{201d}: white keys walk a stored progression"),
            Note("\u{2014} C its first chord, D its second \u{2014} eight to pick"),
            Note("from, 2-5-1 to the quality cycle. Root transposes."),
            Key("e", "in the chord panel: write your own progression"),
            Note("\u{2014} pick each chord's root, quality and slash bass,"),
            Note("save it to your library, enter loads it in."),
            Key("r", "in the editor: learn \u{2014} play a chord, lift,"),
            Note("and the row becomes exactly your voicing."),
            Note("The \u{201c}human\u{201d} knob on both devices loosens timing"),
            Note("and weight so generated notes sound like hands."),
            Note("arp: hold a chord, hear a run. Chain them:"),
            Note("chord \u{2192} arp, one finger, a rolling voicing."),
            Key("enter", "open a panel \u{00b7} j/k knob, h/l adjust"),
            Key("b / d", "bypass / remove \u{00b7} latch is an arp knob"),
            Key("1-4", "in the arp panel: factory feels"),
            Key("c", "commit: print the rack into the clip's notes"),
            Note("The roll shows the rack's output as faint ghost"),
            Note("notes behind yours; commit makes them real and"),
            Note("bypasses the rack \u{2014} one u restores both."),
        ],
    },
    HelpTopic {
        title: "clips",
        summary: "move, stretch, trim, copy",
        body: &[
            Note("With a track selected, h/l walks its clips; the clip"),
            Note("view follows whichever one the cursor is on."),
            Gap,
            Heading("locked to a clip (enter)"),
            Key("h / l", "move it, one beat a press"),
            Key("H / L", "the right edge \u{2014} shrink and stretch"),
            Key("ctrl+h / ctrl+l", "the left edge \u{2014} trim and extend"),
            Key("y / p", "yank \u{00b7} paste after this clip"),
            Key("P", "paste onto another track, same position"),
            Key("d", "duplicate it, straight after itself"),
            Key("esc", "release"),
            Gap,
            Heading("layering"),
            Key("y on the label", "yank the whole arrangement"),
            Key("P elsewhere", "lay it down on the same bars"),
            Note("Record a part, yank the lot, put it under a second"),
            Note("instrument \u{2014} two keys, and every clip keeps its bars."),
            Gap,
            Heading("elsewhere"),
            Key("1-9", "jump to a clip by number"),
            Key("spc+d", "delete the selected clip"),
            Key("u / ctrl+r", "undo \u{00b7} redo"),
            Gap,
            Note("Clips cannot overlap: moving, stretching, trimming and"),
            Note("pasting all stop at the neighbour. Notes keep their"),
            Note("timeline positions when a clip is stretched."),
        ],
    },
    HelpTopic {
        title: "piano roll",
        summary: "write notes, select, stretch, quantize",
        body: &[
            Heading("browsing"),
            Key("h / l", "move between columns"),
            Key("j / k", "move up and down the keyboard"),
            Key("{ / }", "down / up a whole octave at a time"),
            Key("[ / ]", "snap to the nearest note below / above"),
            Key("1-9", "jump to a column"),
            Key("n", "write or erase a note at the cursor"),
            Key("enter", "select the column under the cursor"),
            Note("A clip opens framed on its notes, so you start"),
            Note("looking at the music."),
            Gap,
            Heading("selecting"),
            Key("H / L", "highlight columns left and right"),
            Key("shift+j / k", "highlight rows down and up"),
            Key("d / y / p", "delete \u{00b7} yank \u{00b7} paste the highlight"),
            Key("enter", "lock the highlight, then h/l and H/L stretch it"),
            Gap,
            Heading("one column, one note"),
            Key("h / l", "the left edge of every note in the column"),
            Key("H / L", "the right edge"),
            Key("j / k", "go deeper, to a single note"),
            Gap,
            Heading("note editing (spc+e)"),
            Key("h j k l", "move between notes by proximity"),
            Key("shift+dir", "select as you go"),
            Key("enter", "select the note under the cursor"),
            Key("h/l, j/k", "with a selection: move it"),
            Key("shift+h/l", "stretch its right edge"),
            Key(", / .", "velocity down / up \u{00b7} < > in strides"),
            Key("m", "mute \u{2014} the note stays, the sound goes"),
            Key("d", "delete \u{00b7} esc: drop the selection"),
            Key("e / esc", "leave note editing"),
            Note("Notes draw brighter the harder they were hit; the"),
            Note("header reads the cursor note's velocity out."),
            Gap,
            Key("spc+q", "quantize the clip to a grid"),
            Note("Writing the first note on an empty track makes the"),
            Note("clip; the status bar says how long it is."),
        ],
    },
    HelpTopic {
        title: "step sequencer",
        summary: "the step grid, band by band",
        body: &[
            Note("A track type that makes no sound of its own: it drives"),
            Note("a child instrument. A new one runs from birth, so"),
            Note("write steps and press play."),
            Gap,
            Heading("the grid"),
            Key("j / k", "the rows \u{2014} a kit's sounds, a synth's voices"),
            Key("h / l", "along the steps"),
            Key("n", "write or erase the step under the cursor"),
            Key("a", "accent it \u{00b7} x: clear it"),
            Key("y / p", "yank this step \u{00b7} drop it \u{2014} chord and all"),
            Note("(works from inside the step panel too)"),
            Key("enter", "open the panel for what the cursor is on"),
            Key("[ / ]", "previous / next row, from any depth"),
            Key("1-9", "jump to a step"),
            Gap,
            Heading("the panels (j from the last row)"),
            Key("h / l", "move between knobs"),
            Key("enter", "hold the knob \u{00b7} h/l turns it, H/L strides"),
            Key("esc", "let go, then leave the panel"),
            Note("step: pitch, chord, voicing, gate \u{00b7} lane: sound,"),
            Note("mute, solo \u{00b7} pattern: child, length, rate, swing,"),
            Note("velocities, mode, key."),
            Gap,
            Heading("patterns"),
            Key("h / l", "on the slots row: choose one of the eight"),
            Key("enter", "queue it \u{2014} the header counts it down"),
            Key("c / C", "chain the slot (again for \u{00d7}2) \u{00b7} C clears it"),
            Key("y / p", "off the grid: yank the whole pattern \u{00b7}"),
            Note("paste it into any slot \u{2014} on any track's"),
            Note("sequencer \u{2014} midi, length and all."),
            Key("X", "clear the whole pattern"),
            Gap,
            Heading("playing and printing"),
            Key("t", "run / stop this pattern, and the transport"),
            Key("m / s", "mute / solo the row"),
            Key("r", "step record: a played key writes and moves on"),
            Key(". / _", "recording: a rest \u{00b7} tie the step before"),
            Key("b", "bounce the pattern or chain to a clip"),
        ],
    },
    HelpTopic {
        title: "fingers",
        summary: "the practice room: technique drills",
        body: &[
            Note("spc+f, on any instrument track. Your controller"),
            Note("sounds that track's synth while the room listens"),
            Note("and judges \u{2014} scales, arpeggios, jazz voicings,"),
            Note("bebop lines, all generated in any key with real"),
            Note("published fingerings drawn on the keys."),
            Gap,
            Heading("in the room"),
            Key("j / k", "choose a drill \u{00b7} < > walk keys in 4ths"),
            Key("h", "RH \u{2192} LH \u{2192} hands together"),
            Key("w", "wait (pauses for you) / flow (the clock rolls)"),
            Key("c", "click: every beat \u{00b7} 2&4 \u{00b7} off"),
            Key("[ / ]", "tempo down / up"),
            Key("enter", "start \u{00b7} esc stops, esc again leaves"),
            Gap,
            Heading("the ladder"),
            Note("Three clean reps in a row and the tempo climbs 5."),
            Note("Your best clean tempo is saved per drill, per key,"),
            Note("per hand \u{2014} next time you start where you left off."),
            Note("Flow judges every note against the grid: bias says"),
            Note("rushing or dragging, spread says consistency, and"),
            Note("evenness under 8% is what a conservatory hand does."),
        ],
    },
    HelpTopic {
        title: "effects",
        summary: "chains, the panels, pan and sends",
        body: &[
            Note("Six insert slots on every track, every bus and the"),
            Note("master. The chain is the [trk fx] tab; Enter on a slot"),
            Note("opens its panel beside it."),
            Gap,
            Heading("the chain"),
            Key("j / k", "move between slots"),
            Key("a", "add an effect \u{00b7} d: take one out"),
            Key("enter", "open its panel"),
            Key("b", "bypass \u{2014} the slot stays, the effect steps aside"),
            Key("[ / ]", "move the slot earlier / later in the chain"),
            Note("Order is the sound: an EQ before a compressor is not"),
            Note("the same as one after it, so nothing is ever sorted"),
            Note("for you."),
            Gap,
            Heading("the eq"),
            Key("h / l", "the eight bands (rows on a narrow terminal)"),
            Key("j / k", "the band's controls: type, freq, gain, q, slope"),
            Key("1-8", "jump to a band \u{00b7} n: switch it on or off"),
            Key("enter", "hold a control \u{00b7} h/l turns it, H/L strides"),
            Key("esc", "let go, then leave the panel"),
            Note("Frequencies walk the ISO centres, so a band reads"),
            Note("2.5k rather than 2487. Gain moves half a decibel at a"),
            Note("time and three with a stride."),
            Note("A control the band type does not use is greyed and"),
            Note("will not move \u{2014} a bell has no slope, a shelf no Q."),
            Note("The curve over the bands is drawn from the filter's"),
            Note("own response, at the rate the engine is running."),
            Gap,
            Heading("the reverb and the delay"),
            Key("j / k", "pick a knob \u{00b7} h/l turns it, H/L strides"),
            Key("enter", "hold it, so j/k stop moving \u{00b7} esc lets go"),
            Note("The delay has two axes: mode is what the repeats"),
            Note("sound like (digital, bbd, tape) and route is where"),
            Note("they go (stereo, ping-pong, mono). Either with"),
            Note("either \u{2014} a tape ping-pong is a real setting."),
            Note("Sync on follows the tempo; turning it off carries"),
            Note("the time over in milliseconds rather than jumping."),
            Note("Feedback goes past 100%: the loop is bounded by a"),
            Note("saturator, so it sings instead of running away."),
            Note("heads belongs to the tape and wander to the bbd;"),
            Note("either one greyed will not move, and says why."),
            Gap,
            Heading("pan and sends"),
            Key("h / l", "on the track row: pan, send A, send B"),
            Key("enter", "hold one \u{00b7} h/l moves it, esc lets go"),
            Note("Sends are post-fader and open from silence. The top"),
            Note("bar shows the safety limiter's reduction when the"),
            Note("mix is loud enough to need it."),
        ],
    },
    HelpTopic {
        title: "instruments",
        summary: "the [inst] panel, patches, MIDI",
        body: &[
            Note("Selecting a track opens its instrument. The [inst]"),
            Note("tab in the clip view is the whole panel, in columns;"),
            Note("the narrow [synth] strip on the left is the same"),
            Note("controls and the same cursor."),
            Gap,
            Heading("the panel"),
            Key("tab", "cycle the clip view's tabs, in this order:"),
            Note("[trk fx] [synth] \u{00b7} [inst] [piano] [settings]"),
            Note("\u{2014} and [seq] first, on a sequencer track."),
            Key("j / k", "move between controls, down each column"),
            Key("h / l", "turn the one under the cursor"),
            Key("esc", "back to the tracks pane"),
            Gap,
            Note("The first control is always the patch selector, and"),
            Note("moving it reloads the whole panel. Selectors step by"),
            Note("position; knobs move by a fraction of their travel."),
            Gap,
            Heading("playing it"),
            Note("MIDI input goes to the selected track, so choosing a"),
            Note("track is how you choose what your keyboard plays."),
            Key("spc+!", "panic, if a note ever hangs"),
            Key("M", "teach a controller's knob the control here"),
        ],
    },
    HelpTopic {
        title: "controllers",
        summary: "teach your own knobs and pads (MIDI learn)",
        body: &[
            Note("Any MIDI controller's knobs, faders and pads can be"),
            Note("taught what to do. Point at a control, press M, then"),
            Note("move a knob or press a pad on the controller."),
            Gap,
            Heading("where M learns"),
            Key("[inst]/[synth]", "the instrument control under the cursor"),
            Key("fader, pan, snd", "the selected track's level, pan or send"),
            Key("rec, loop, met", "on the transport pane: that switch"),
            Key("esc", "call a learn off \u{00b7} any other key does too"),
            Gap,
            Heading("the map (spc+c)"),
            Note("Every switch and strip control, and every instrument"),
            Note("control a knob has learned. Play, stop and next track"),
            Note("are taught from here."),
            Key("j / k", "walk the list"),
            Key("enter", "learn the row: move a knob or press a pad"),
            Key("d", "forget the row (it asks first)"),
            Gap,
            Heading("how a knob behaves"),
            Note("A knob moves the selected track, whichever it is. One"),
            Note("knob can be cutoff on the Prophet-6 and tone on the"),
            Note("Rhodes: teach it on each. On an instrument it was not"),
            Note("taught, it moves the control in the same place on the"),
            Note("panel as the last one it learned."),
            Note("A knob that is not where the value is does nothing"),
            Note("until it reaches it, so nothing jumps. Endless"),
            Note("encoders are recognised by themselves and step."),
            Note("Pads are buttons: they learn switches only."),
            Note("Learned knobs no longer reach the instrument as their"),
            Note("raw CC; the mod wheel, pedal and keys play as before."),
            Note("The map is kept for this computer, not in the song."),
            Note("The Phosphor Deck is never learned from."),
        ],
    },
    HelpTopic {
        title: "presets & sessions",
        summary: "saving sounds and saving songs",
        body: &[
            Heading("instrument presets (spc+w)"),
            Key("j / k", "walk the bank"),
            Key("enter", "load the one under the cursor"),
            Key("enter", "on <save new>: name and store the panel"),
            Key("d", "delete it (it asks first)"),
            Key("esc", "close"),
            Gap,
            Heading("sessions"),
            Key("ctrl+s", "save \u{2014} straight back to the open file"),
            Key("spc+s", "save under a name \u{2014} a list, not a path"),
            Key("spc+o", "open one \u{2014} a list, not a path"),
            Gap,
            Note("The save list is the open list with a name line:"),
            Note("type the name, enter writes it into the folder you"),
            Note("are looking at. Enter on a project already there"),
            Note("takes its name; enter again overwrites it, after it"),
            Note("asks. Esc writes nothing."),
            Gap,
            Heading("the file picker"),
            Key("j / k", "walk the list \u{00b7} enter opens what it is on"),
            Key("h", "up a folder \u{00b7} enter on one walks into it"),
            Key("typing", "narrows the list \u{00b7} names the file on a save"),
            Key("/", "type a path instead \u{00b7} esc closes"),
            Note("spc+o lists your projects; a on a sampler pad lists"),
            Note("your samples, with this session's own takes at the"),
            Note("top. Typing makes j and k letters, and the arrows"),
            Note("move the cursor from then on. On a save they are"),
            Note("letters from the first press \u{2014} a name has to be"),
            Note("able to start with one. The footer says which."),
            Gap,
            Heading("where they live"),
            Note("One folder, wherever you started phosphor from:"),
            Note("<app dir>/sessions \u{2014} ~/.phosphor on macOS and"),
            Note("Linux, %APPDATA%\\phosphor on Windows. Saving and"),
            Note("opening both start there. Presets and the theme"),
            Note("preference live there too."),
        ],
    },
    HelpTopic {
        title: "export",
        summary: "the song as a wav or mp3 file",
        body: &[
            Key("spc+b", "open the export panel, on \u{25b6} export"),
            Key("enter", "export \u{2014} or, on to, choose folder and name"),
            Key("j / k", "pick a row"),
            Key("h / l", "change it"),
            Key("esc", "close \u{00b7} while exporting: cancel"),
            Gap,
            Heading("the rows"),
            Note("what: the song, bar 1 to its end and the tail \u{2014}"),
            Note("or the loop brace, exactly, with held notes kept."),
            Note("format: wav 24-bit, 16-bit (dithered), 32-bit"),
            Note("float, mp3, or wav + mp3 from one render."),
            Note("rate: the song's own, 44.1 or 48 kHz."),
            Gap,
            Note("Files go to ~/Music/Phosphor unless you pick"),
            Note("another folder. Mutes and solos play as they are;"),
            Note("the metronome never does. It asks before writing"),
            Note("over a file, and esc leaves the old one alone."),
            Note("The song keeps its settings: next time it is"),
            Note("spc+b enter. Headless: phosphor --export a.phos a.wav"),
        ],
    },
    HelpTopic {
        title: "themes",
        summary: "nine palettes, and where the choice is kept",
        body: &[
            Key("spc+v", "cycle to the next theme"),
            Gap,
            Note("Nine palettes, in this order:"),
            Note("Phosphor \u{00b7} SpaceVim \u{00b7} Gruvbox \u{00b7} Midnight"),
            Note("Dracula \u{00b7} Nord \u{00b7} Jellybean \u{00b7} Catppuccin"),
            Note("SpaceVim2"),
            Gap,
            Note("The name of the one you land on is shown on the"),
            Note("bottom bar as you cycle."),
            Gap,
            Note("The choice is written to config.json in the"),
            Note("application folder \u{2014} ~/.phosphor on macOS and"),
            Note("Linux, %APPDATA%\\phosphor on Windows \u{2014} and is read"),
            Note("back the next time Phosphor starts."),
            Gap,
            Note("Every colour on the screen comes from the palette,"),
            Note("this help page included."),
        ],
    },
    HelpTopic {
        title: "shortcuts",
        summary: "the keys that work everywhere",
        body: &[
            Heading("global"),
            Key("spc", "this menu \u{00b7} spc again, or esc, closes it"),
            Key("spc+h", "these help topics"),
            Key("tab / shift+tab", "next / previous pane"),
            Key("esc", "back one level, anywhere"),
            Key("u", "undo \u{00b7} ctrl+r: redo"),
            Key("ctrl+s", "save the session"),
            Key("ctrl+c", "quit \u{00b7} q from the tracks pane"),
            Key("+ / -", "tempo"),
            Key("spc+!", "panic"),
            Gap,
            Heading("the space menu"),
            Key("j / k", "move \u{00b7} enter: choose"),
            Key("tab", "switch between actions and help"),
            Key("<key>", "any shortcut fires straight from the menu"),
            Gap,
            Note("A held control \u{2014} a fader, a knob, a step grid knob"),
            Note("\u{2014} takes every key it is given until esc lets go."),
        ],
    },
];

/// How tall a help card is: as tall as the topic needs, capped by the
/// terminal and by [`HELP_BOX_MAX`].
///
/// Shared by the overlay that draws it and the loop that tells the menu how
/// much of a topic is on the screen, so scrolling and drawing cannot come to
/// different answers about where the bottom is.
#[must_use]
pub fn help_box_height(rows: u16, body_len: usize) -> u16 {
    let wanted = u16::try_from(body_len.saturating_add(3)).unwrap_or(HELP_BOX_MAX);
    wanted.min(HELP_BOX_MAX).min(rows.saturating_sub(2)).max(4)
}

/// The lines of a topic that fit in that card: the borders and the footer
/// are not topic.
#[must_use]
pub fn help_page_rows(rows: u16, body_len: usize) -> usize {
    (help_box_height(rows, body_len) as usize).saturating_sub(3)
}

/// The tallest the help body is allowed to be, however tall the terminal is.
const HELP_BOX_MAX: u16 = 24;

#[cfg(test)]
mod tests {
    use super::*;

    /// A pad that remembers an instrument says which pad and which
    /// instrument on the title, and marks the row the cursor opened on.
    ///
    /// The defect this pins: the menu already opened standing on the
    /// remembered row, which without a word for it reads as a list that
    /// scrolled by itself.
    #[test]
    fn the_pad_picker_says_what_the_pad_already_remembers() {
        let mut modal = InstrumentModal::new();
        let pad = crate::sampler::SamplerState::pad_of_note(60).unwrap();

        // Nothing remembered: the plain title, no marker, cursor at the top.
        modal.open_for_pad(2, pad, None);
        assert_eq!(modal.title(), "record this pad from");
        assert_eq!(modal.cursor, 0);
        assert!(!modal.is_remembered(modal.selected()));

        // Remembered: the pad's name, the instrument, and the row marked.
        modal.open_for_pad(2, pad, Some(InstrumentType::DX7));
        assert_eq!(modal.title(), "source for C4 \u{00b7} now: dx7");
        assert_eq!(modal.selected(), InstrumentType::DX7, "the cursor is not on it");
        assert!(modal.is_remembered(InstrumentType::DX7));
        assert!(!modal.is_remembered(InstrumentType::Rhodes), "a second row was marked");
    }

    /// The add-track menu is not a pad picker, whatever the last pad pick
    /// left behind.
    #[test]
    fn the_add_track_menu_never_wears_a_pads_memory() {
        let mut modal = InstrumentModal::new();
        modal.open_for_pad(0, 0, Some(InstrumentType::DX7));
        modal.open_for_track();
        assert_eq!(modal.title(), "add instrument");
        assert_eq!(modal.remembered, None);
        for &instrument in InstrumentType::ALL {
            assert!(!modal.is_remembered(instrument), "{instrument:?} was marked on a track menu");
        }
    }

    /// The title stays short enough for the box to grow to it on the
    /// narrowest terminal this runs in.
    ///
    /// The menu's box is measured from the title and capped by the terminal,
    /// so a title longer than the screen is the one case the renderer cannot
    /// rescue — and what it would cut is the end, which is the instrument.
    /// That the whole of it reaches the screen is checked where the screen is
    /// (`test_sampler::the_picker_says_what_the_pad_already_remembers`); this
    /// is the bound that makes it possible.
    #[test]
    fn the_longest_pad_title_still_fits_an_eighty_column_terminal() {
        let mut modal = InstrumentModal::new();
        let longest = InstrumentType::ALL
            .iter()
            .copied()
            .filter(|i| i.is_recordable_source())
            .map(|i| {
                modal.open_for_pad(0, 0, Some(i));
                modal.title().chars().count()
            })
            .max()
            .unwrap();
        // A#0 is as wide as a key name on the bed gets, and every title has
        // to leave room for the two spaces a border title is padded with and
        // the two corners either side of them.
        modal.open_for_pad(0, 1, Some(InstrumentType::Synth));
        assert!(modal.title().contains("A#0"), "{}", modal.title());
        assert!(longest + 6 <= 80, "a {longest}-column title needs a box wider than the screen");
    }
}
