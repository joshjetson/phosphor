//! What a step sequencer's rows are called.
//!
//! A drum row is named by the job its sound does on the track's kit — `BD`
//! for the kick wherever that kit keeps it — so the same row reads the same
//! on every kit. See [`phosphor_app::sequencer::kit_rows`].

use phosphor_app::sequencer::SequencerState;
use phosphor_dsp::drum_rack::{DrumKit, DrumRole};

/// The short name of a drum voice, for a lane pinned to one on `kit`.
///
/// Two characters, because the lane strip is eight of these across and
/// `BD SD CH OH` is what the front panel of the machine this is imitating
/// says. A sound the kit names a role for is called by the role
/// ([`role_label`]); on a kit laid out on General MIDI a few more notes have
/// a General MIDI name; anything else reads as its note number, which is
/// still enough to tell two lanes apart. Not its note name: `F#5` is three
/// characters, and a wider column costs an eighty-column screen its full
/// sixteen steps.
pub(super) fn drum_label(note: u8, kit: Option<DrumKit>) -> String {
    let mut out = String::new();
    write_drum_label(&mut out, note, kit);
    out
}

/// [`drum_label`], written into `out` — a frame's readout writes it into
/// a line on the stack rather than a new string each time.
pub(super) fn write_drum_label(out: &mut impl std::fmt::Write, note: u8, kit: Option<DrumKit>) {
    // No machine named reads as General MIDI, the map new rows start on.
    let kit = kit.unwrap_or(DrumKit::Kit808);
    if let Some(role) = kit.role_of(note) {
        let _ = out.write_str(role_label(role));
        return;
    }
    // General MIDI's other notes: the second toms, crash and ride, and the
    // percussion a lane is likeliest to be pointed at.
    const NAMES: [(u8, &str); 12] = [
        (43, "LT"), (47, "MT"), (50, "HT"), (52, "CY"), (53, "RB"), (54, "TM"),
        (55, "SP"), (56, "CB"), (57, "CR"), (59, "RD"), (60, "BG"), (75, "CL"),
    ];
    let _ = match NAMES.iter().find(|(n, _)| *n == note) {
        Some((_, name)) if kit.is_gm() => out.write_str(name),
        _ => write!(out, "{note}"),
    };
}

/// A drum track's key in the piano roll, in `width` cells: the sound the
/// kit plays there, as a drum rack's rows are named rather than numbered.
/// A kit that names its sounds gives the family and number (`snare 12`) or
/// the pad's name; a machine gives its panel's letters (`BD`); a key that
/// plays nothing reads as its note.
pub(crate) fn key_label(note: u8, kit: DrumKit, width: usize) -> String {
    match kit.sound_name(note) {
        Some((family, Some(number))) => {
            let number = number.to_string();
            let family: String = family.chars().take(width.saturating_sub(number.len() + 1)).collect();
            format!("{family} {number}")
        }
        Some((name, None)) => phosphor_app::state::elide_right(name, width),
        None => {
            let label = drum_label(note, Some(kit));
            if label.parse::<u8>().is_ok() { phosphor_app::format::note_name(note) } else { label }
        }
    }
}

/// A role's two letters, as a drum machine's panel prints them; the second
/// kick and the second snare carry a 2.
fn role_label(role: DrumRole) -> &'static str {
    match role {
        DrumRole::Kick => "BD",
        DrumRole::AltKick => "B2",
        DrumRole::Snare => "SD",
        DrumRole::AltSnare => "S2",
        DrumRole::Rim => "RS",
        DrumRole::Clap => "CP",
        DrumRole::ClosedHat => "CH",
        DrumRole::PedalHat => "PH",
        DrumRole::OpenHat => "OH",
        DrumRole::LowTom => "LT",
        DrumRole::MidTom => "MT",
        DrumRole::HighTom => "HT",
        DrumRole::Crash => "CR",
        DrumRole::Ride => "RD",
    }
}

/// What a lane is called on the strip — and in any message about it, so the
/// flash names the row the way the grid does. `kit` is the machine the
/// track plays ([`phosphor_app::state::TrackState::drum_kit`]).
pub(crate) fn lane_label(state: &SequencerState, kit: Option<DrumKit>, index: usize) -> String {
    let lane = &state.pattern().lanes[index];
    if lane.is_pitched() {
        format!("L{}", index + 1)
    } else {
        drum_label(lane.note, kit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phosphor_app::sequencer::kit_rows::drum_rows;

    fn row_names(kit: DrumKit) -> Vec<String> {
        drum_rows(kit).iter().map(|&note| drum_label(note, Some(kit))).collect()
    }

    /// The rows read as the machine's panel on every kit: the toms on a
    /// General MIDI kit, the second kick, second snare and pedal hat on one
    /// without them.
    #[test]
    fn rows_are_named_by_their_job_on_the_kit() {
        assert_eq!(row_names(DrumKit::Kit808), ["BD", "SD", "CH", "OH", "CP", "LT", "MT", "HT"]);
        assert_eq!(row_names(DrumKit::KitPlatinum), ["BD", "SD", "CH", "OH", "CP", "B2", "S2", "PH"]);
        assert_eq!(row_names(DrumKit::KitBasement), ["BD", "SD", "CH", "OH", "CP", "B2", "S2", "PH"]);
    }

    /// A note with no job: its General MIDI name on a kit laid out that
    /// way, its number otherwise — never a General MIDI name on a kit whose
    /// note 60 is a kick, not a bongo.
    #[test]
    fn other_notes_are_named_by_the_kit_s_layout() {
        assert_eq!(drum_label(54, Some(DrumKit::Kit909)), "TM");
        assert_eq!(drum_label(60, Some(DrumKit::Kit909)), "BG");
        assert_eq!(drum_label(61, Some(DrumKit::Kit909)), "61");
        assert_eq!(drum_label(60, Some(DrumKit::KitPlatinum)), "60");
        assert_eq!(drum_label(54, Some(DrumKit::KitPlatinum)), "54");
    }
}
