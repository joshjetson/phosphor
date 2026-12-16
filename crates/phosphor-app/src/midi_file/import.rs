//! A read MIDI file made into tracks for the song that is open.
//!
//! Each part becomes a whole track — an instrument on the nearest General
//! MIDI sound ([`super::gm`]), one clip holding its notes and controllers —
//! built here as plain [`TrackState`]s, so the front end gives them sound
//! by the road every rebuilt track takes (an undo, a duplicate).
//!
//! **Where it lands.** Into an empty song at bar 1, and the song takes the
//! file's tempo and signatures with it. Into a song with music in it, at
//! the start of the bar the playhead is in, keeping the song's own map:
//! the notes are musical ticks, so they land on the same beats either way,
//! and the result says what tempo the file had.

use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::{bpm_words, TempoMap};

use super::{counted, gm, Part, SongMidi};
use crate::state::{Clip, TrackState};

/// What an import makes.
#[derive(Debug, Clone)]
pub struct Import {
    /// One per part, in the file's order.
    pub tracks: Vec<TrackState>,
    /// The map the song takes — the file's — when it takes one.
    pub tempo: Option<TempoMap>,
    /// What came in and where: "2 tracks at bar 6".
    pub headline: String,
    /// Whose tempo the song now has, when that is worth saying. Each line
    /// here is short: the status bar is sixty columns on the smallest
    /// screen and cuts from the right, so what matters most goes first.
    pub tempo_note: Option<String>,
    /// What the file held that did not come in as it was, in words.
    pub left_out: Vec<String>,
}

impl Import {
    /// The whole result in one line.
    #[must_use]
    pub fn summary(&self) -> String {
        std::iter::once(self.headline.as_str())
            .chain(self.tempo_note.as_deref())
            .chain(self.left_out.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" \u{00b7} ")
    }
}

/// Make `song` into tracks for a song holding `existing`, whose map is
/// `map` and whose playhead is at `playhead`. The error is a sentence.
pub fn plan(song: &SongMidi, existing: &[TrackState], map: &TempoMap, playhead: i64) -> Result<Import, String> {
    check(song)?;
    let empty = crate::timeline::song_end(existing).is_none();
    let tempo = if empty { taken(song, map) } else { None };
    let in_force = tempo.as_ref().unwrap_or(map);
    let at = if empty { 0 } else { map.bar_start(map.bar_at(playhead.max(0))) };
    // New tracks go in before the buses, and take the colours of the
    // places they land in.
    let first = existing.iter().position(TrackState::is_bus).unwrap_or(existing.len());
    let tracks = song
        .parts
        .iter()
        .enumerate()
        .map(|(i, part)| track_of(part, at, in_force, TrackState::colour_at(first + i)))
        .collect();

    let headline = format!("{} at bar {}", counted(song.parts.len(), "track", "tracks"), in_force.bar_at(at) + 1);
    // The file's tempo is the one at its top.
    let file_tempo = song.tempos.iter().min_by_key(|t| t.tick).map(|t| t.centibpm);
    let tempo_note = match (&tempo, file_tempo) {
        (Some(_), Some(file)) => Some(format!("{} bpm from the file", bpm_words(file))),
        (None, Some(file)) if !empty && file != map.base_centibpm() => {
            Some(format!("kept {} bpm (file: {})", bpm_words(map.base_centibpm()), bpm_words(file)))
        }
        _ => None,
    };
    let mut notes = Vec::new();
    if song.timecode {
        notes.push("frame-timed: laid out at 120 bpm".into());
    }
    let left = song.left_out;
    if left.program_changes > 0 {
        notes.push(format!("{} skipped", counted(left.program_changes, "program change", "program changes")));
    }
    if left.silent_parts > 0 {
        notes.push(format!("{} skipped", counted(left.silent_parts, "silent channel", "silent channels")));
    }
    if left.signatures > 0 {
        notes.push(format!("{} skipped", counted(left.signatures, "odd signature", "odd signatures")));
    }
    Ok(Import { tracks, tempo, headline, tempo_note, left_out: notes })
}

/// Whether a read file has anything to import. The error is a sentence.
pub fn check(song: &SongMidi) -> Result<(), String> {
    if song.parts.is_empty() {
        return Err("the MIDI file has no notes in it \u{00b7} nothing imported".into());
    }
    Ok(())
}

/// The map an empty song takes from the file: the file's tempos and its
/// signatures, each kept from the song where the file states none. `None`
/// when that is the map the song already has.
fn taken(song: &SongMidi, map: &TempoMap) -> Option<TempoMap> {
    if song.tempos.is_empty() && song.meters.is_empty() {
        return None;
    }
    let tempos = if song.tempos.is_empty() { map.tempos().to_vec() } else { song.tempos.clone() };
    let meters = if song.meters.is_empty() { map.meters().to_vec() } else { song.meters.clone() };
    // The song's sections and end mark stay: the file has none, and the
    // player may have named the song's parts before bringing music in.
    let taken = TempoMap::new(tempos, meters).with_sections(map.sections().to_vec(), map.end());
    (taken != *map).then_some(taken)
}

/// One part as a track, its music `at` ticks into the song.
///
/// One clip, from the bar line the first note is in to the bar line after
/// the music ends. Controllers set before the first note — the volume and
/// the bend range a file sets up at its top — come in at the clip's start,
/// so they still set the stage without dragging the clip back to bar 1.
fn track_of(part: &Part, at: i64, map: &TempoMap, colour: usize) -> TrackState {
    let first = part.notes.iter().map(|n| n.start_tick).min().unwrap_or(0) + at;
    let last = part
        .notes
        .iter()
        .map(|n| n.start_tick + n.duration_ticks)
        .chain(part.controls.iter().map(|e| e.tick + 1))
        .max()
        .unwrap_or(0)
        + at;
    let start = map.bar_start(map.bar_at(first));
    let end = map.bar_at_or_after(last);
    let notes = part.notes.iter().map(|n| NoteSnapshot { start_tick: n.start_tick + at - start, ..*n }).collect();
    let mut clip = Clip::of_notes(start, end - start, notes);
    clip.number = 1;
    clip.controls = part.controls.iter().map(|e| ClipEvent { tick: (e.tick + at - start).max(0), ..*e }).collect();

    let (instrument, params) = gm::panel_for(part.channel, part.program);
    let mut track = TrackState::new(&name_of(part), colour, false, TrackKind::Instrument, vec![clip]);
    track.instrument_type = Some(instrument);
    track.synth_params = params;
    track
}

/// What a track is called: the MIDI track's own name, with the channel on
/// the end when that track played several; the instrument family's word
/// when the file named nothing. Cut to what a strip draws.
fn name_of(part: &Part) -> String {
    let room = TrackState::NAME_CHARS;
    match &part.name {
        Some(name) if part.shares_track => {
            let channel = format!(" {}", part.channel + 1);
            let base: String = name.chars().take(room - channel.len()).collect();
            format!("{}{channel}", base.trim_end())
        }
        Some(name) => name.chars().take(room).collect::<String>().trim_end().to_string(),
        None => gm::family(part.channel, part.program).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::InstrumentType;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};

    fn part(channel: u8, program: Option<u8>, name: Option<&str>, notes: &[(i64, i64)]) -> Part {
        Part {
            name: name.map(str::to_string),
            channel,
            program,
            shares_track: false,
            notes: notes
                .iter()
                .map(|&(start, len)| NoteSnapshot { note: 60, velocity: 100, start_tick: start, duration_ticks: len, muted: false })
                .collect(),
            controls: Vec::new(),
        }
    }

    fn song(parts: Vec<Part>) -> SongMidi {
        SongMidi {
            parts,
            tempos: vec![TempoPoint { tick: 0, centibpm: 9_600, ramp: false }],
            meters: vec![MeterPoint { tick: 0, sig: Signature { num: 3, den: 4 } }],
            ..SongMidi::default()
        }
    }

    fn busy() -> Vec<TrackState> {
        let mut tracks = crate::state::initial_tracks();
        let mut synth = TrackState::new("s", 0, false, TrackKind::Instrument, vec![Clip::of_notes(0, 3840, part(0, None, None, &[(0, 960)]).notes)]);
        synth.instrument_type = Some(InstrumentType::Synth);
        tracks.insert(0, synth);
        tracks
    }

    /// An empty song takes the file's tempo and meter and the music lands
    /// at bar 1, whatever the playhead says.
    #[test]
    fn an_empty_song_takes_the_files_map() {
        let file = song(vec![part(0, Some(0), Some("Grand Piano"), &[(2880, 960)])]);
        let made = plan(&file, &crate::state::initial_tracks(), &TempoMap::default(), 99_999).unwrap();
        let map = made.tempo.clone().expect("the file's map");
        assert_eq!(map.base_centibpm(), 9_600);
        assert_eq!(map.signature_at(0), Signature { num: 3, den: 4 });
        let track = &made.tracks[0];
        assert_eq!(track.name, "Grand Pi");
        assert_eq!(track.instrument_type, Some(InstrumentType::DX7));
        // In 3/4 the note at the second bar's top is in a clip of that bar.
        assert_eq!((track.clips[0].start_tick, track.clips[0].length_ticks), (2880, 2880));
        assert_eq!(track.clips[0].notes[0].start_tick, 0);
        assert_eq!(made.summary(), "1 track at bar 1 \u{00b7} 96 bpm from the file");
    }

    /// An empty song with its sections named and its end marked keeps
    /// them when it takes the file's tempo.
    #[test]
    fn an_empty_song_keeps_its_sections_and_end() {
        let file = song(vec![part(0, Some(0), None, &[(0, 960)])]);
        let sections = vec![phosphor_core::tempo_map::SectionPoint { tick: 0, name: "intro".into() }];
        let map = TempoMap::default().with_sections(sections.clone(), Some(4 * 3840));
        let made = plan(&file, &crate::state::initial_tracks(), &map, 0).unwrap();
        let taken = made.tempo.expect("the file's map");
        assert_eq!(taken.base_centibpm(), 9_600);
        assert_eq!(taken.sections(), &sections[..]);
        assert_eq!(taken.end(), Some(4 * 3840));
    }

    /// A song with music keeps its own map, says what the file's was, and
    /// takes the music at the start of the bar the playhead is in.
    #[test]
    fn a_busy_song_keeps_its_map_and_takes_the_music_at_the_playhead() {
        let file = song(vec![part(9, Some(25), None, &[(0, 240)]), part(1, Some(33), None, &[(960, 960)])]);
        let map = TempoMap::constant(12_800);
        let made = plan(&file, &busy(), &map, 3840 * 4 + 10).unwrap();
        assert!(made.tempo.is_none());
        let drums = &made.tracks[0];
        assert_eq!((drums.name.as_str(), drums.instrument_type), ("drums", Some(InstrumentType::DrumRack)));
        assert_eq!(drums.clips[0].start_tick, 3840 * 4, "the bar the playhead is in");
        let bass = &made.tracks[1];
        assert_eq!(bass.name, "bass");
        assert_eq!(bass.clips[0].start_tick, 3840 * 4);
        assert_eq!(bass.clips[0].notes[0].start_tick, 960);
        assert_eq!((drums.color_index, bass.color_index), (1, 2), "colours carry on from the song's tracks");
        assert_eq!(
            made.summary(),
            "2 tracks at bar 5 \u{00b7} kept 128 bpm (file: 96)"
        );
    }

    /// Controllers before the first note set the stage at the clip's top;
    /// one after the last note keeps the clip open to reach it.
    #[test]
    fn early_controllers_move_to_the_clip_and_late_ones_widen_it() {
        let mut lead = part(0, None, None, &[(3840, 960)]);
        lead.controls = vec![
            ClipEvent { tick: 0, status: 0xB0, data1: 7, data2: 90 },
            ClipEvent { tick: 3840 * 2, status: 0xE0, data1: 0, data2: 64 },
        ];
        let made = plan(&song(vec![lead]), &busy(), &TempoMap::default(), 0).unwrap();
        let clip = &made.tracks[0].clips[0];
        assert_eq!((clip.start_tick, clip.length_ticks), (3840, 3840 * 2));
        assert_eq!(clip.controls[0].tick, 0);
        assert_eq!(clip.controls[1].tick, 3840);
    }

    #[test]
    fn names_fit_a_strip_and_carry_their_channel_when_they_share_a_track() {
        let mut both = part(2, Some(48), Some("Strings and Brass"), &[(0, 1)]);
        assert_eq!(name_of(&both), "Strings");
        both.shares_track = true;
        assert_eq!(name_of(&both), "String 3");
        both.channel = 11;
        assert_eq!(name_of(&both), "Strin 12");
        assert_eq!(name_of(&part(3, Some(48), None, &[(0, 1)])), "ensemble");
    }

    /// A General MIDI song the way a DAW writes one — 480 PPQ, a conductor
    /// track with a tempo change and a bar of 2/4, lyrics, a sustain pedal,
    /// an expression swell, drums on 10 with the 808 program, and one
    /// track holding a trumpet and a flute on two channels — read and
    /// imported into an empty song.
    #[test]
    fn a_general_midi_song_imports_whole() {
        use midly::{MetaMessage as Meta, MidiMessage as Msg, TrackEvent, TrackEventKind as Kind};
        let ev = |delta: u32, kind| TrackEvent { delta: delta.into(), kind };
        let midi = |channel: u8, message| Kind::Midi { channel: channel.into(), message };
        let program = |channel: u8, p: u8| midi(channel, Msg::ProgramChange { program: p.into() });
        let on = |channel: u8, key: u8| midi(channel, Msg::NoteOn { key: key.into(), vel: 96.into() });
        let off = |channel: u8, key: u8| midi(channel, Msg::NoteOn { key: key.into(), vel: 0.into() });
        let cc = |channel: u8, c: u8, v: u8| midi(channel, Msg::Controller { controller: c.into(), value: v.into() });
        let bar = 4 * 480;
        // Four quarter notes a track, starting on bar 1.
        let part = |name: &'static [u8], channel: u8, p: u8, key: u8| {
            let mut events = vec![ev(0, Kind::Meta(Meta::TrackName(name))), ev(0, program(channel, p))];
            for _ in 0..4 {
                events.push(ev(0, on(channel, key)));
                events.push(ev(480, off(channel, key)));
            }
            events.push(ev(0, Kind::Meta(Meta::EndOfTrack)));
            events
        };
        let conductor = vec![
            ev(0, Kind::Meta(Meta::TrackName(b"Song"))),
            ev(0, Kind::Meta(Meta::Tempo(625_000.into()))), // 96
            ev(0, Kind::Meta(Meta::TimeSignature(4, 2, 24, 8))),
            ev(2 * bar, Kind::Meta(Meta::Tempo(576_923.into()))), // 104
            ev(0, Kind::Meta(Meta::TimeSignature(2, 2, 24, 8))),
            ev(0, Kind::Meta(Meta::Lyric(b"la"))),
            ev(0, Kind::Meta(Meta::EndOfTrack)),
        ];
        let mut piano = part(b"Piano", 0, 0, 60);
        piano.insert(2, ev(0, cc(0, 64, 127)));
        let mut strings = part(b"Strings", 2, 48, 67);
        strings.insert(2, ev(0, cc(2, 11, 40)));
        let mut horns = part(b"Horns", 3, 56, 72);
        horns.insert(2, ev(0, program(4, 73)));
        horns.insert(3, ev(0, on(4, 84)));
        horns.insert(4, ev(0, off(4, 84)));
        let tracks = vec![conductor, piano, part(b"Bass", 1, 33, 36), strings, part(b"Drums", 9, 25, 36), horns];
        let mut file = midly::Smf::new(midly::Header::new(midly::Format::Parallel, midly::Timing::Metrical(480.into())));
        file.tracks = tracks;
        let mut bytes = Vec::new();
        file.write_std(&mut bytes).unwrap();

        let song = super::super::read::read(&bytes).unwrap();
        let made = plan(&song, &crate::state::initial_tracks(), &TempoMap::default(), 0).unwrap();
        let got: Vec<_> = made
            .tracks
            .iter()
            .map(|t| (t.name.as_str(), t.instrument_type.unwrap(), t.clips[0].notes.len()))
            .collect();
        use InstrumentType as I;
        assert_eq!(
            got,
            vec![
                ("Piano", I::DX7, 4),
                ("Bass", I::DX7, 4),
                ("Strings", I::Juno60, 4),
                ("Drums", I::DrumRack, 4),
                ("Horns 4", I::DX7, 4),
                ("Horns 5", I::DX7, 1),
            ]
        );
        let kit = crate::factory::index_of(I::DrumRack, &made.tracks[3].synth_params);
        assert_eq!(kit.and_then(|k| crate::factory::name(I::DrumRack, k)), Some("808"));
        assert_eq!(made.tracks[0].clips[0].controls, vec![ClipEvent { tick: 0, status: 0xB0, data1: 64, data2: 127 }]);
        let map = made.tempo.clone().unwrap();
        assert_eq!(map.tempos().iter().map(|t| (t.tick, t.centibpm)).collect::<Vec<_>>(), vec![(0, 9_600), (2 * 3840, 10_400)]);
        assert_eq!(map.signature_at(2 * 3840), Signature { num: 2, den: 4 });
        assert_eq!(made.summary(), "6 tracks at bar 1 \u{00b7} 96 bpm from the file");
    }

    #[test]
    fn a_file_with_no_notes_imports_nothing_and_says_so() {
        let refused = plan(&SongMidi::default(), &busy(), &TempoMap::default(), 0).unwrap_err();
        assert_eq!(refused, "the MIDI file has no notes in it \u{00b7} nothing imported");
    }
}
