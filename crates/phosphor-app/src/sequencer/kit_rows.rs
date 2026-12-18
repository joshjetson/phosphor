//! A drum pattern's rows, as the kit under them names its sounds.
//!
//! Each row of a drum pattern is pinned to one note, and which note is the
//! kick depends on the kit: most kits are laid out on General MIDI, but not
//! all of them (see [`phosphor_dsp::drum_rack::DrumRole`]). So the rows are
//! chosen by role — kick, snare, closed hat — and the kit says which note
//! each role is on.
//!
//! When the kit knob moves, the rows move with it, the way a drum machine's
//! BD row stays the bass drum whatever kit is loaded. A row still where the
//! old kit put it goes where the new kit puts that row; a row the player
//! re-pointed keeps its job on the new kit if the kit has that sound, and
//! keeps its note if it does not. Stepping through the kits and back
//! therefore leaves untouched rows exactly where they started.
//!
//! A row carries only its note, not where it came from, so one case does not
//! round-trip: a row pointed at the second kick, second snare or pedal hat
//! sits on the very note a kit with no toms puts a tom row on. Switching to
//! such a kit and back reads it as that tom row, and it comes back as a tom.
//! `u` undoes the switch. Remembering each row's history to avoid that would
//! be state in every saved pattern for one corner of one knob.

use phosphor_core::pattern::LANES;
use phosphor_dsp::drum_rack::{DrumKit, DrumRole};

use super::ops::SeqEffect;
use super::{SequencerState, SLOTS};

/// The job each row has, in the order a drum machine's front panel puts
/// them: bass drum, snare, closed hat, open hat, clap and three toms.
const ROW_ROLES: [DrumRole; LANES] = [
    DrumRole::Kick,
    DrumRole::Snare,
    DrumRole::ClosedHat,
    DrumRole::OpenHat,
    DrumRole::Clap,
    DrumRole::LowTom,
    DrumRole::MidTom,
    DrumRole::HighTom,
];

/// What fills a row whose role the kit has no sound for, in the order a
/// player would reach for them. A silent row looks broken.
const SPARE_ROLES: [DrumRole; 6] = [
    DrumRole::AltKick,
    DrumRole::AltSnare,
    DrumRole::PedalHat,
    DrumRole::Rim,
    DrumRole::Crash,
    DrumRole::Ride,
];

/// The rows on a kit laid out on General MIDI, and on a new pattern before
/// any kit has been chosen.
pub(super) const fn gm_rows() -> [u8; LANES] {
    let mut rows = [0; LANES];
    let mut i = 0;
    while i < LANES {
        rows[i] = ROW_ROLES[i].gm_note();
        i += 1;
    }
    rows
}

/// The notes a drum pattern's rows start on for `kit`.
///
/// A role the kit lacks takes the first spare role it has that no row
/// holds yet; with none left, the row keeps the General MIDI note, which is
/// silent on that kit rather than a second copy of another row.
#[must_use]
pub fn drum_rows(kit: DrumKit) -> [u8; LANES] {
    let mut spares = SPARE_ROLES.into_iter().filter_map(|role| kit.role_note(role));
    std::array::from_fn(|i| {
        let role = ROW_ROLES[i];
        kit.role_note(role).or_else(|| spares.next()).unwrap_or(role.gm_note())
    })
}

/// What moving a pattern's rows to another kit did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Follow {
    /// The slots whose rows moved: the only patterns the audio thread needs
    /// again.
    pub moved: SeqEffect,
    /// The roles that could not follow because the new kit has no sound
    /// for them, each once.
    pub kept: Vec<DrumRole>,
    /// The rows, a bit per row of the grid, that kept their note in any slot.
    pub kept_rows: u8,
}

/// Move every drum row of every slot from kit `from` to kit `to`, by the
/// rule in the module notes.
pub fn follow_kit(state: &mut SequencerState, from: DrumKit, to: DrumKit) -> Follow {
    let mut follow = Follow::default();
    if from == to {
        return follow;
    }
    let (old_rows, new_rows) = (drum_rows(from), drum_rows(to));
    for slot in 0..SLOTS {
        for (i, lane) in state.patterns[slot].lanes.iter_mut().enumerate() {
            if lane.is_pitched() {
                continue;
            }
            let note = if lane.note == old_rows[i] {
                new_rows[i]
            } else if let Some(role) = from.role_of(lane.note) {
                to.role_note(role).unwrap_or_else(|| {
                    if !follow.kept.contains(&role) {
                        follow.kept.push(role);
                    }
                    follow.kept_rows |= 1 << i;
                    lane.note
                })
            } else {
                lane.note
            };
            if note != lane.note {
                lane.note = note;
                follow.moved.patterns |= SeqEffect::slot(slot as u8).patterns;
            }
        }
    }
    follow
}

/// What to say when rows could not follow onto `to`, if any did not.
fn kept_words(to: DrumKit, follow: &Follow) -> Option<String> {
    match follow.kept.as_slice() {
        [] => None,
        [role] => Some(format!("{} has no {} \u{00b7} those rows keep their note", to.label(), role.name())),
        _ => Some(match follow.kept_rows.count_ones() {
            1 => format!("1 row keeps its note: {} lacks those sounds", to.label()),
            rows => format!("{rows} rows keep their note: {} lacks those sounds", to.label()),
        }),
    }
}

/// What a kit change did to a drum sequencer's rows, for the front end to
/// act on once: the slots to send, and words for a row that stayed put.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Followed {
    pub moved: SeqEffect,
    pub kept: Option<String>,
}

impl crate::state::NavState {
    /// The kit a track's drum rows are laid out for: its machine, when the
    /// track is a sequencer driving a Drum Rack.
    #[must_use]
    pub fn rows_kit(&self, track_idx: usize) -> Option<DrumKit> {
        let track = self.tracks.get(track_idx)?;
        track.sequencer.as_ref()?;
        track.drum_kit()
    }

    /// The undo scope for a write to control `param` of a track's own panel,
    /// or to the whole panel when `param` is `None`.
    ///
    /// The panel alone, except where the write can move the kit under a drum
    /// sequencer's rows: there the rows follow, and the patterns ride along so
    /// one `u` puts back the knob and the rows together.
    #[must_use]
    pub fn panel_undo_scope(&self, track_idx: usize, param: Option<usize>) -> crate::state::undo::UndoScope {
        use crate::state::undo::UndoScope;
        let moves_kit = param.is_none_or(|p| p == phosphor_dsp::drum_rack::P_KIT);
        if moves_kit && self.rows_kit(track_idx).is_some() {
            UndoScope::SeqChild { track_idx }
        } else {
            UndoScope::SynthParams { track_idx }
        }
    }

    /// After a write to a track's panel: when it moved a drum sequencer's kit
    /// off `from`, move the rows to the new kit — see the module notes.
    ///
    /// What it did is left in [`Self::kit_rows_followed`] for the front end:
    /// the patterns whose rows moved, which are the only ones it sends — a
    /// step between two kits laid out alike sends none — and, when a row
    /// could not follow, the one thing worth saying. Added to whatever the
    /// front end has not taken yet, so two steps before one send lose
    /// nothing; the newest words win.
    pub fn follow_kit_rows(&mut self, track_idx: usize, from: Option<DrumKit>) {
        let (Some(from), Some(to)) = (from, self.rows_kit(track_idx)) else { return };
        let Some(state) = self.tracks[track_idx].sequencer.as_deref_mut() else { return };
        let follow = follow_kit(state, from, to);
        let kept = kept_words(to, &follow);
        if follow.moved == SeqEffect::NOTHING && kept.is_none() {
            return;
        }
        let pending = self.kit_rows_followed.take();
        let moved = SeqEffect {
            patterns: follow.moved.patterns | pending.as_ref().map_or(0, |p| p.moved.patterns),
            ..follow.moved
        };
        let kept = kept.or(pending.and_then(|p| p.kept));
        self.kit_rows_followed = Some(Followed { moved, kept });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequencer::DEFAULT_DRUM_LANES;
    use crate::state::InstrumentType;
    use phosphor_dsp::drum_rack::KIT_COUNT;

    fn platinum() -> DrumKit {
        DrumKit::KitPlatinum
    }

    /// Every General MIDI kit starts on the rows a new pattern has always
    /// had; Platinum Era, with no toms, fills them with its second kick, its
    /// second snare and its pedal hat.
    #[test]
    fn rows_come_from_the_kit() {
        for index in 0..KIT_COUNT {
            let kit = DrumKit::from_index(index);
            if kit.is_gm() {
                assert_eq!(drum_rows(kit), DEFAULT_DRUM_LANES, "{}", kit.label());
            }
        }
        assert_eq!(DEFAULT_DRUM_LANES, [36, 38, 42, 46, 39, 41, 45, 48]);
        // Platinum Era names its own notes; its rows are those parts, in
        // the order the General MIDI rows play them.
        let part = |role| platinum().role_note(role).unwrap();
        use phosphor_dsp::drum_rack::DrumRole as R;
        let parts = [R::Kick, R::Snare, R::ClosedHat, R::OpenHat, R::Clap, R::AltKick, R::AltSnare, R::PedalHat];
        assert_eq!(drum_rows(platinum()), parts.map(part));
        assert_eq!(drum_rows(DrumKit::KitBasement), [36, 38, 42, 46, 39, 35, 40, 44]);
    }

    /// Every row a kit starts on plays a sound on it, and no two rows are
    /// the same note. Platinum Backline names too few parts to fill all
    /// eight; its spare rows keep their General MIDI notes, which are its
    /// own percussion.
    #[test]
    fn every_kit_s_rows_are_its_own_sounds_once_each() {
        for index in 0..KIT_COUNT {
            let kit = DrumKit::from_index(index);
            let rows = drum_rows(kit);
            for (i, &note) in rows.iter().enumerate() {
                let own = || phosphor_dsp::drum_rack::backline_sounds().any(|s| s.0 == note && s.1 == "perc");
                let plays = kit.role_of(note).is_some() || (kit == DrumKit::KitBackline && own());
                assert!(plays, "{} row {i}", kit.label());
                assert!(!rows[..i].contains(&note), "{} row {i} repeats", kit.label());
            }
        }
    }

    /// Onto Platinum and back: untouched rows land on each kit's own rows
    /// and come home unchanged, a re-pointed row keeps its job where it can,
    /// and a job the kit lacks keeps its note and is reported.
    #[test]
    fn rows_follow_the_kit_and_come_back() {
        let mut state = SequencerState::new(InstrumentType::DrumRack);
        let rim = DrumRole::Rim.gm_note();
        let pedal = DrumRole::PedalHat.gm_note();
        state.patterns[2].lanes[0].note = pedal;
        state.patterns[3].lanes[7].note = rim;
        let before = state.clone();

        let follow = follow_kit(&mut state, DrumKit::Kit808, platinum());
        assert_eq!(follow.kept, vec![DrumRole::Rim]);
        assert_eq!(follow.kept_rows, 1 << 7);
        assert_eq!(follow.moved, SeqEffect::all_slots(), "every slot's rows moved");
        assert_eq!(state.patterns[0].lanes.map(|l| l.note), drum_rows(platinum()));
        assert_eq!(state.patterns[2].lanes[0].note, platinum().role_note(DrumRole::PedalHat).unwrap());
        assert_eq!(state.patterns[3].lanes[7].note, rim, "no rim on platinum: kept");

        assert!(follow_kit(&mut state, platinum(), DrumKit::Kit909).kept.is_empty());
        assert_eq!(state, before);

        // Between two kits laid out alike nothing moves, so nothing is sent.
        let between = follow_kit(&mut state, DrumKit::Kit909, DrumKit::Kit808);
        assert_eq!(between, Follow::default());
    }

    /// Every message a kit change can show fits the sixty-column status
    /// line, whichever kit lacks whichever sound.
    #[test]
    fn what_is_said_fits_the_status_line() {
        for index in 0..KIT_COUNT {
            let kit = DrumKit::from_index(index);
            let lacks: Vec<DrumRole> = DrumRole::ALL.into_iter().filter(|&r| kit.role_note(r).is_none()).collect();
            for &role in &lacks {
                let one = Follow { kept: vec![role], kept_rows: 1, ..Follow::default() };
                let words = kept_words(kit, &one).unwrap();
                assert!(words.chars().count() <= 60, "{words}");
            }
            let all = Follow { kept: lacks.clone(), kept_rows: 0xFF, ..Follow::default() };
            if let Some(words) = kept_words(kit, &all) {
                assert!(words.chars().count() <= 60, "{words}");
            }
        }
    }

    /// A song saved with General MIDI rows under Platinum Era opens with
    /// those rows: only the knob moving the kit moves them, never a load.
    #[test]
    fn a_saved_song_s_rows_open_as_they_were() {
        use crate::sequencer::SessionSequencer;
        use phosphor_dsp::drum_rack::{kit_knob, P_KIT, PARAM_DEFAULTS};
        let state = SequencerState::new(InstrumentType::DrumRack);
        let mut params = PARAM_DEFAULTS.to_vec();
        params[P_KIT] = kit_knob(platinum().index());
        let stored = SessionSequencer::from_state(&state, InstrumentType::DrumRack, &params);
        let json = serde_json::to_string(&stored).unwrap();
        let read: SessionSequencer = serde_json::from_str(&json).unwrap();
        assert_eq!(read.to_state().pattern_at(0).lanes.map(|l| l.note), DEFAULT_DRUM_LANES);
    }

    /// A melodic pattern's rows take their pitch from the steps and are
    /// never touched.
    #[test]
    fn a_melodic_pattern_does_not_follow() {
        let mut state = SequencerState::new(InstrumentType::Juno60);
        let before = state.clone();
        follow_kit(&mut state, DrumKit::Kit808, platinum());
        assert_eq!(state, before);
    }
}
