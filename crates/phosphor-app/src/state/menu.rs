//! Menu state — FxMenu, InstrumentModal, the preset browser, the
//! confirm and input modals, quantize. The space menu is `space_menu`, help
//! is `help`.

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
