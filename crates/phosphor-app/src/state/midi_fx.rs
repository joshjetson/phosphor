//! UI-side mirror of the MIDI-effect layer: what sits in a track's
//! pre-instrument slots, so the strip, the chain list, the session file and
//! the undo stack all read one place. The audio thread holds the real
//! effects; this is the front end's copy of their settings, edited through
//! the one path that also tells the mixer.

use phosphor_core::fx::FxParamInfo;
use phosphor_core::midi_fx::tonnetz::colour::Colour;
use phosphor_core::midi_fx::tonnetz::pads::{Grid, GRID_LABELS};
use phosphor_core::midi_fx::tonnetz::{
    Mode, BASS_LABELS, KEYS_LABELS, TONNETZ_BASS_PARAM, TONNETZ_CHORD_PARAM, TONNETZ_FIRST_PARAM, TONNETZ_HIGH_PARAM,
    TONNETZ_KEYS_PARAM, TONNETZ_LATCH_PARAM, TONNETZ_LOW_PARAM, TONNETZ_MODE_LABELS, TONNETZ_MODE_PARAM, TONNETZ_PADS_PARAM,
    TONNETZ_PARAMS, TONNETZ_REPEAT_PARAM, TONNETZ_SPLIT_PARAM, TONNETZ_START_PARAM, TONNETZ_TRAIL_PARAM,
    TONNETZ_VOICING_PARAM, REPEAT_LABELS, TRIAD_LABELS,
};
use phosphor_core::midi_fx::{
    ARP_PARAMS, CHORDULATOR_PARAMS, CHORDULATOR_SPLIT_PARAM, CHORD_PARAMS, COLOR_LABELS, FIT_LABELS, HOLD_LABELS,
    KEY_LABELS, LEFT_LABELS, MODE_LABELS, NOTE_NAMES, PROG_LABELS, RATE_LABELS, SCALE_LABELS, STYLE_LABELS,
    VOICING_LABELS,
};

mod pitched;
mod print;
pub use pitched::*;
pub use print::*;

/// Which MIDI effect a slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiFxType {
    Chord,
    Chordulator,
    Tonnetz,
    Arp,
    /// Lights another track's sounding keys on this track's roll — see
    /// [`crate::wingman`]. It makes no sound and never reaches the audio
    /// thread, so it stands last, after every device that does.
    Wingman,
}

impl MidiFxType {
    /// Every type, in menu order — which is the chain's order: the chord
    /// device leads, the chordulator fits what it plays, the Tonnetz walks
    /// its chords, the arp runs last, and the wingman, which plays nothing,
    /// after them all.
    pub const ALL: [MidiFxType; 5] =
        [MidiFxType::Chord, MidiFxType::Chordulator, MidiFxType::Tonnetz, MidiFxType::Arp, MidiFxType::Wingman];

    /// What the menu and the chain list call it.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Chord => "chord",
            Self::Chordulator => "chordulator",
            Self::Tonnetz => "tonnetz",
            Self::Arp => "arp",
            Self::Wingman => "wingman",
        }
    }

    /// Whether the device reads its notes as pitches — harmony a drum
    /// kit's keys or a sampler's pads would turn into the wrong sounds.
    /// The arp only repeats notes, and a rolled hi-hat is an arp on a kit.
    /// The wingman lights pitches, which a kit's rows are not.
    #[must_use]
    pub fn needs_pitches(self) -> bool {
        !matches!(self, Self::Arp)
    }

    /// Whether the device is in the signal path at all: everything but the
    /// wingman, which only draws. Its slot sits after every one that is,
    /// so the audio thread's rack and this one number their devices alike
    /// and a command for the wingman's slot finds nothing there.
    #[must_use]
    pub fn in_signal_path(self) -> bool {
        self != Self::Wingman
    }

    /// Where the device goes in a rack holding `rack`: its place in the
    /// canonical chain, whatever order the devices were added in.
    #[must_use]
    pub fn slot_in(self, rack: &[MidiFxInstance]) -> usize {
        let order = |t: MidiFxType| Self::ALL.iter().position(|&a| a == t).unwrap_or(0);
        rack.iter().take_while(|s| order(s.fx_type) < order(self)).count()
    }

    /// What the add menu calls it — marked, because it lands in the MIDI
    /// rack rather than the insert chain.
    #[must_use]
    pub fn menu_label(self) -> &'static str {
        match self {
            Self::Chord => "chord \u{00b7} midi",
            Self::Chordulator => "chordulator \u{00b7} midi",
            Self::Tonnetz => "tonnetz \u{00b7} midi",
            Self::Arp => "arp \u{00b7} midi",
            Self::Wingman => "wingman \u{00b7} midi",
        }
    }

    /// The stable name sessions store and the mixer builds from. The
    /// mixer builds nothing from `wingman`, and a build that does not know
    /// the name drops the slot and opens the song.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Chord => "chord",
            Self::Chordulator => "chordulator",
            Self::Tonnetz => "tonnetz",
            Self::Arp => "arp",
            Self::Wingman => "wingman",
        }
    }

    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// The type's parameter table, shared with the audio-thread effect.
    #[must_use]
    pub fn params(self) -> &'static [FxParamInfo] {
        match self {
            Self::Chord => &CHORD_PARAMS,
            Self::Chordulator => &CHORDULATOR_PARAMS,
            Self::Tonnetz => &TONNETZ_PARAMS,
            Self::Arp => &ARP_PARAMS,
            // Its one setting is a track, not a number: see
            // [`MidiFxInstance::source`].
            Self::Wingman => &[],
        }
    }

    /// The label a parameter's current value reads as, for parameters whose
    /// numbers name things rather than measure them.
    #[must_use]
    pub fn value_label(self, param: usize, value: f32) -> Option<&'static str> {
        let idx = value.round() as usize;
        match (self, param) {
            (Self::Arp, 0) => STYLE_LABELS.get(idx).copied(),
            (Self::Arp, 1) => RATE_LABELS.get(idx).copied(),
            (Self::Arp, 4) => Some(if value >= 0.5 { "hold" } else { "off" }),
            (Self::Arp, 5) if value < 0.5 => Some("as played"),
            (Self::Chord, 0) => NOTE_NAMES.get(idx % 12).copied(),
            (Self::Chord, 1) => SCALE_LABELS.get(idx).copied(),
            (Self::Chord, 2) => COLOR_LABELS.get(idx).copied(),
            (Self::Chord, 3) => VOICING_LABELS.get(idx).copied(),
            (Self::Chord, 5) => Some(["off", "root -1 oct", "root -2 oct"][idx.min(2)]),
            (Self::Chord, 7) => MODE_LABELS.get(idx).copied(),
            (Self::Chord, 8) if idx < PROG_LABELS.len() => PROG_LABELS.get(idx).copied(),
            (Self::Chord, 8) => Some("user"),
            (Self::Chord, 10) => KEY_LABELS.get(idx).copied(),
            (Self::Chordulator, 1) => FIT_LABELS.get(idx).copied(),
            (Self::Chordulator, 2) => LEFT_LABELS.get(idx).copied(),
            (Self::Chordulator, 3) => HOLD_LABELS.get(idx).copied(),
            (Self::Tonnetz, 0) => TONNETZ_MODE_LABELS.get(idx).copied(),
            (Self::Tonnetz, TONNETZ_START_PARAM) => TRIAD_LABELS.get(idx).copied(),
            (Self::Tonnetz, TONNETZ_VOICING_PARAM) => VOICING_LABELS.get(idx.min(1)).copied(),
            (Self::Tonnetz, TONNETZ_BASS_PARAM) => BASS_LABELS.get(idx).copied(),
            (Self::Tonnetz, TONNETZ_CHORD_PARAM) => Some(Colour::from_knob(idx.min(255) as u8).label()),
            (Self::Tonnetz, TONNETZ_LATCH_PARAM) => HOLD_LABELS.get(idx).copied(),
            (Self::Tonnetz, TONNETZ_TRAIL_PARAM) if idx == 0 => Some("off"),
            (Self::Tonnetz, TONNETZ_PADS_PARAM) => GRID_LABELS.get(idx).copied(),
            (Self::Tonnetz, TONNETZ_KEYS_PARAM) => KEYS_LABELS.get(idx.min(1)).copied(),
            (Self::Tonnetz, TONNETZ_REPEAT_PARAM) => REPEAT_LABELS.get(idx.min(1)).copied(),
            _ => None,
        }
    }
}

/// The arp's factory feels: a musician judges a device by its first
/// sound, so the panel's number keys land somewhere musical at once.
/// (name, [(param, value)]) — parameters not listed keep their setting.
pub const ARP_PRESETS: [(&str, [(usize, f32); 5]); 4] = [
    // style, rate, gate, octaves, swing
    ("rhodes 8ths", [(0, 0.0), (1, 2.0), (2, 75.0), (3, 1.0), (6, 56.0)]),
    ("dilla 16ths", [(0, 3.0), (1, 5.0), (2, 45.0), (3, 1.0), (6, 58.0)]),
    ("wide updown", [(0, 2.0), (1, 5.0), (2, 60.0), (3, 2.0), (6, 50.0)]),
    ("chord pulse", [(0, 4.0), (1, 2.0), (2, 40.0), (3, 1.0), (6, 54.0)]),
];

impl MidiFxType {
    /// The split knob's index, on the devices that split the keyboard.
    #[must_use]
    pub fn split_param(self) -> Option<usize> {
        match self {
            Self::Chord => Some(4),
            Self::Chordulator => Some(CHORDULATOR_SPLIT_PARAM),
            Self::Tonnetz => Some(TONNETZ_SPLIT_PARAM),
            Self::Arp | Self::Wingman => None,
        }
    }

    /// Whether a parameter is a key on the keyboard — a split, or the
    /// Tonnetz's range — and reads as a note name.
    #[must_use]
    pub fn is_note_param(self, param: usize) -> bool {
        Some(param) == self.split_param()
            || (self == Self::Tonnetz && matches!(param, TONNETZ_LOW_PARAM | TONNETZ_HIGH_PARAM | TONNETZ_FIRST_PARAM))
    }

    /// Whether a knob does anything with the others where they are: the
    /// Tonnetz's split only in the simple layout, its pad layout only on
    /// the pads — and the first pad only for a layout that has one to set;
    /// its range everywhere but the grid, whose keys set the register; the
    /// keys knob only on the grid, and latch there only for one chord at a
    /// time; repeat everywhere but the grid, whose keys never move. The
    /// panel draws the rest dim, so no knob turns without a sound.
    #[must_use]
    pub fn param_active(self, params: &[f32], param: usize) -> bool {
        if self != Self::Tonnetz {
            return true;
        }
        let at = |i: usize| params.get(i).copied().unwrap_or(TONNETZ_PARAMS[i].default).round().max(0.0) as u8;
        let mode = tonnetz_mode(params);
        match param {
            TONNETZ_SPLIT_PARAM => mode == Mode::Simple,
            TONNETZ_PADS_PARAM => mode == Mode::Pads,
            TONNETZ_FIRST_PARAM => mode == Mode::Pads && Grid::from_index(at(TONNETZ_PADS_PARAM)) != Grid::Launchpad,
            TONNETZ_LOW_PARAM | TONNETZ_HIGH_PARAM | TONNETZ_REPEAT_PARAM => mode != Mode::Grid,
            TONNETZ_KEYS_PARAM => mode == Mode::Grid,
            TONNETZ_LATCH_PARAM => mode != Mode::Grid || at(TONNETZ_KEYS_PARAM) == 0,
            _ => true,
        }
    }

    /// The words a parameter's value reads as on the panel — the label
    /// where the number names a thing, the note name for the split, the
    /// plain number with its unit for everything else.
    #[must_use]
    pub fn value_text(self, param: usize, value: f32) -> String {
        if let Some(label) = self.value_label(param, value) {
            return label.to_string();
        }
        if self.is_note_param(param) {
            return crate::format::note_name(value.round().clamp(0.0, 127.0) as u8);
        }
        let unit = self.params().get(param).map(|p| p.unit).unwrap_or("");
        format!("{value:.0}{unit}")
    }
}

/// How a Tonnetz's knobs read its keys: its mode knob, or the default for
/// a session too old to hold one.
#[must_use]
pub fn tonnetz_mode(params: &[f32]) -> Mode {
    let value = params.get(TONNETZ_MODE_PARAM).copied().unwrap_or(TONNETZ_PARAMS[TONNETZ_MODE_PARAM].default);
    Mode::from_index(value.round().max(0.0) as u8)
}

/// Which half of a track's combined rack a cursor position names. The
/// chain list draws MIDI slots above the audio inserts — top to bottom is
/// the order the signal flows — and one cursor walks both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RackSlot {
    Midi(usize),
    Audio(usize),
    /// An LFO, by its place on the track (see [`crate::lfo::Lfos`]).
    Lfo(usize),
    /// The track's send into the return in this slot: the sends block,
    /// one row a return, in the order the returns stand.
    Send(phosphor_core::fx::ReturnSlot),
    /// The sends block's last row, `+ new return`.
    NewReturn,
}

/// One slot's front-end state: the type, the switch, the settings.
#[derive(Debug, Clone, PartialEq)]
pub struct MidiFxInstance {
    pub fx_type: MidiFxType,
    pub bypass: bool,
    pub params: Vec<f32>,
    /// The chord device's user progression, when one is loaded — resolved
    /// chords, not a library reference, so the session owns its sound even
    /// if the library changes later.
    pub custom_chords: Vec<phosphor_core::midi_fx::UserChord>,
    /// What the panel calls the loaded progression.
    pub custom_name: String,
    /// The wingman's source: the track whose keys it lights. `None` on
    /// every other device, and on a wingman not pointed anywhere yet.
    pub source: Option<crate::wingman::Source>,
}

impl MidiFxInstance {
    /// A fresh instance at the type's defaults.
    #[must_use]
    pub fn new(fx_type: MidiFxType) -> Self {
        Self {
            fx_type,
            bypass: false,
            params: fx_type.params().iter().map(|p| p.default).collect(),
            custom_chords: Vec::new(),
            custom_name: String::new(),
            source: None,
        }
    }

    /// In the signal path right now: switched on, and a device that plays
    /// notes — the wingman only ever draws.
    #[must_use]
    pub fn is_active(&self) -> bool {
        !self.bypass && self.fx_type.in_signal_path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The UI's parameter table and the audio thread's must be the same
    /// table — a panel drawing ranges the effect does not have is a lie.
    #[test]
    fn the_panel_table_matches_the_effect() {
        use phosphor_core::midi_fx::MidiEffect as _;
        let arp = phosphor_core::midi_fx::Arpeggiator::new();
        let table = MidiFxType::Arp.params();
        assert_eq!(arp.parameter_count(), table.len());
        for (i, info) in table.iter().enumerate() {
            let theirs = arp.parameter_info(i).expect("effect param missing");
            assert_eq!(theirs, *info, "param {i} diverged");
            assert_eq!(arp.get_parameter(i), info.default, "default {i} diverged");
        }
    }
}
/// The progression editor: a small modal over the chord panel where a
/// progression is written one chord at a time — root, quality, slash bass
/// — browsed against the library, named, saved, and loaded into the
/// device. Cursors and a working copy only; the library file and the
/// device both change through `App` methods.
#[derive(Debug, Default)]
pub struct ProgEditor {
    pub open: bool,
    /// The chord slot in the rack this editor is working for.
    pub slot: usize,
    pub row: usize,
    /// 0 = root, 1 = quality, 2 = bass.
    pub col: usize,
    pub chords: Vec<phosphor_core::midi_fx::UserChord>,
    pub name: String,
    /// The library as loaded when the editor opened.
    pub library: Vec<crate::progressions::UserProgression>,
    pub lib_cursor: usize,
    /// Learn mode: the editor is listening to the controller, and the next
    /// chord played replaces the cursor's row.
    pub learn_armed: bool,
    /// The keys currently down while learning.
    learn_held: Vec<u8>,
    /// Every key touched during this learn gesture.
    learn_captured: Vec<u8>,
}

impl ProgEditor {
    /// Open over `slot`, seeded from what the device already holds — its
    /// loaded progression, or a one-chord starting point.
    pub fn open_for(
        &mut self,
        slot: usize,
        chords: &[phosphor_core::midi_fx::UserChord],
        name: &str,
        library: Vec<crate::progressions::UserProgression>,
    ) {
        self.open = true;
        self.slot = slot;
        self.row = 0;
        self.col = 0;
        self.chords = if chords.is_empty() {
            vec![phosphor_core::midi_fx::UserChord::pick(0, 1, -1)]
        } else {
            chords.to_vec()
        };
        self.name = if name.is_empty() { "untitled".to_string() } else { name.to_string() };
        self.library = library;
        self.lib_cursor = 0;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.learn_armed = false;
        self.learn_held.clear();
        self.learn_captured.clear();
    }

    /// Arm or cancel learn. Armed, the next chord played on the controller
    /// replaces the cursor's row with exactly the shape of the hand.
    pub fn toggle_learn(&mut self) -> bool {
        self.learn_armed = !self.learn_armed;
        self.learn_held.clear();
        self.learn_captured.clear();
        self.learn_armed
    }

    /// A key went down while learning.
    pub fn learn_note_on(&mut self, note: u8) {
        if !self.learn_armed {
            return;
        }
        if !self.learn_held.contains(&note) {
            self.learn_held.push(note);
        }
        if !self.learn_captured.contains(&note) {
            self.learn_captured.push(note);
        }
    }

    /// A key came up. When the last one does, the gesture is the chord:
    /// the lowest note is the root, everything else its intervals, exactly
    /// as spaced. Returns true when a chord was captured.
    pub fn learn_note_off(&mut self, note: u8) -> bool {
        if !self.learn_armed {
            return false;
        }
        self.learn_held.retain(|&n| n != note);
        if !self.learn_held.is_empty() || self.learn_captured.is_empty() {
            return false;
        }
        let mut notes = std::mem::take(&mut self.learn_captured);
        notes.sort_unstable();
        let low = notes[0];
        let intervals: Vec<i8> = notes
            .iter()
            .take(8)
            .map(|&n| (n - low).min(120) as i8)
            .collect();
        let chord =
            phosphor_core::midi_fx::UserChord::learned((low % 12) as i8, &intervals, -1);
        if let Some(slot) = self.chords.get_mut(self.row) {
            *slot = chord;
        }
        self.learn_armed = false;
        true
    }

    pub fn move_row(&mut self, delta: i32) {
        let max = self.chords.len().saturating_sub(1) as i32;
        self.row = (self.row as i32 + delta).clamp(0, max) as usize;
    }

    pub fn move_col(&mut self, delta: i32) {
        self.col = (self.col as i32 + delta).rem_euclid(3) as usize;
    }

    /// Turn the selected cell. Roots and basses walk the pitch classes,
    /// the bass with an "off" stop below C; qualities walk the dictionary.
    pub fn adjust(&mut self, delta: i32) {
        let Some(chord) = self.chords.get_mut(self.row) else { return };
        match self.col {
            0 => chord.root = (i32::from(chord.root) + delta).rem_euclid(12) as i8,
            1 => {
                let n = phosphor_core::midi_fx::QUALITIES.len() as i32;
                chord.quality = (i32::from(chord.quality) + delta).rem_euclid(n) as u8;
            }
            _ => {
                // -1 (off) .. 11, stopping at the ends.
                chord.bass = (i32::from(chord.bass) + delta).clamp(-1, 11) as i8;
            }
        }
    }

    /// Add a chord after the cursor, copying it — the next chord in a
    /// progression usually starts life as a variation of the last.
    pub fn add_chord(&mut self) -> bool {
        if self.chords.len() >= phosphor_core::midi_fx::MAX_USER_CHORDS {
            return false;
        }
        let template = self.chords.get(self.row).copied().unwrap_or(
            phosphor_core::midi_fx::UserChord::pick(0, 1, -1),
        );
        self.chords.insert(self.row + 1, template);
        self.row += 1;
        true
    }

    /// Remove the cursor's chord; the last one stays — an empty
    /// progression is not a thing the editor can hold.
    pub fn remove_chord(&mut self) -> bool {
        if self.chords.len() <= 1 {
            return false;
        }
        self.chords.remove(self.row);
        self.row = self.row.min(self.chords.len() - 1);
        true
    }

    /// Step through the library, loading the entry under the cursor into
    /// the working copy. Returns the loaded name, if the library has any.
    pub fn cycle_library(&mut self, delta: i32) -> Option<String> {
        if self.library.is_empty() {
            return None;
        }
        let n = self.library.len() as i32;
        self.lib_cursor = (self.lib_cursor as i32 + delta).rem_euclid(n) as usize;
        let entry = &self.library[self.lib_cursor];
        self.chords = entry.wire_chords();
        self.name = entry.name.clone();
        self.row = self.row.min(self.chords.len().saturating_sub(1));
        Some(entry.name.clone())
    }

    /// The working copy as a library entry.
    #[must_use]
    pub fn to_progression(&self) -> crate::progressions::UserProgression {
        crate::progressions::UserProgression {
            name: self.name.clone(),
            chords: self
                .chords
                .iter()
                .map(crate::progressions::StoredChord::from_wire)
                .collect(),
        }
    }
}

#[cfg(test)]
mod editor_tests {
    use super::*;

    /// The editor's cell walk: roots wrap, qualities wrap, the bass stops
    /// at "off" below C.
    #[test]
    fn cells_turn_within_their_ranges() {
        let mut ed = ProgEditor::default();
        ed.open_for(0, &[], "", Vec::new());
        ed.adjust(-1);
        assert_eq!(ed.chords[0].root, 11, "the root should wrap under C");
        ed.move_col(1);
        ed.adjust(-2);
        assert_eq!(
            ed.chords[0].quality,
            (phosphor_core::midi_fx::QUALITIES.len() - 1) as u8,
            "the quality should wrap"
        );
        ed.move_col(1);
        ed.adjust(-5);
        assert_eq!(ed.chords[0].bass, -1, "the bass should stop at off");
        ed.adjust(3);
        assert_eq!(ed.chords[0].bass, 2);
    }

    /// Add copies the cursor's chord; remove keeps at least one; the cap
    /// is one chord per white key.
    #[test]
    fn add_and_remove_hold_the_shape() {
        let mut ed = ProgEditor::default();
        ed.open_for(0, &[phosphor_core::midi_fx::UserChord::pick(9, 5, -1)], "x", Vec::new());
        assert!(ed.add_chord());
        assert_eq!(ed.chords.len(), 2);
        assert_eq!(ed.chords[1].root, 9, "the new chord should copy the cursor's");
        for _ in 0..10 {
            ed.add_chord();
        }
        assert_eq!(ed.chords.len(), phosphor_core::midi_fx::MAX_USER_CHORDS, "the cap broke");
        while ed.remove_chord() {}
        assert_eq!(ed.chords.len(), 1, "the last chord must stay");
    }

    /// Learn: arm, play a spread chord, lift — the row becomes exactly
    /// that shape, root from the lowest key.
    #[test]
    fn learn_captures_the_hand() {
        let mut ed = ProgEditor::default();
        ed.open_for(0, &[], "", Vec::new());
        assert!(ed.toggle_learn());
        // A rolled Dm9 shape, wide: D3 C4 E4 F4 A4.
        for n in [50u8, 60, 64, 65, 69] {
            ed.learn_note_on(n);
        }
        // Lift in a different order; the chord commits on the last off.
        assert!(!ed.learn_note_off(60));
        assert!(!ed.learn_note_off(50));
        assert!(!ed.learn_note_off(65));
        assert!(!ed.learn_note_off(64));
        assert!(ed.learn_note_off(69), "the last lift should commit");
        assert!(!ed.learn_armed, "learn should disarm after a capture");
        let c = ed.chords[0];
        assert_eq!(c.quality, phosphor_core::midi_fx::LEARNED_QUALITY);
        assert_eq!(c.root, 2, "the root should be the lowest key's pitch class");
        assert_eq!(&c.custom[..5], &[0, 10, 14, 15, 19], "the spacing changed");
    }

    /// Turning the quality cell of a learned chord walks back into the
    /// dictionary instead of wrapping through 255.
    #[test]
    fn turning_a_learned_quality_returns_to_the_dictionary() {
        let mut ed = ProgEditor::default();
        ed.open_for(0, &[phosphor_core::midi_fx::UserChord::learned(0, &[0, 4, 7], -1)], "", Vec::new());
        ed.move_col(1);
        ed.adjust(1);
        assert!(
            usize::from(ed.chords[0].quality) < phosphor_core::midi_fx::QUALITIES.len(),
            "the quality should land in the dictionary, got {}",
            ed.chords[0].quality
        );
    }

    /// Browsing the library loads entries into the working copy.
    #[test]
    fn the_library_browses_into_the_editor() {
        let lib = vec![
            crate::progressions::UserProgression { name: "a".into(), chords: vec![crate::progressions::StoredChord::Tuple((0, 1, -1))] },
            crate::progressions::UserProgression {
                name: "b".into(),
                chords: vec![crate::progressions::StoredChord::Tuple((2, 5, -1)), crate::progressions::StoredChord::Tuple((7, 10, -1))],
            },
        ];
        let mut ed = ProgEditor::default();
        ed.open_for(0, &[], "", lib);
        // The cursor starts at 0; the first step lands on entry 1.
        assert_eq!(ed.cycle_library(1).as_deref(), Some("b"));
        assert_eq!(ed.chords.len(), 2);
        assert_eq!(ed.name, "b");
        assert_eq!(ed.cycle_library(1).as_deref(), Some("a"));
        assert_eq!(ed.chords.len(), 1);
    }
}
