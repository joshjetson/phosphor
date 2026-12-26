//! The bytes of a Standard MIDI File, read into a [`SongMidi`].
//!
//! Types 0 and 1 both come out the same shape: a part per MIDI track per
//! channel that plays notes. A type 0 file is one track holding every
//! channel, so it splits by channel; a type 1 file's tracks usually hold
//! one channel each, and one that holds several splits the same way. Type 2
//! — several unrelated songs in one file — is refused in words.
//!
//! Time is rescaled to Phosphor's 960 ticks to the quarter on the way in,
//! rounding to the nearest tick, so a 480 or a 96 PPQ file lands on the
//! same beats it was written on.

use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use phosphor_core::clip::{ClipEvent, NoteSnapshot};
use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};
use phosphor_core::transport::Transport;

use super::{flip_tempo, LeftOut, Part, SongMidi};

/// Read a MIDI file. The error is a sentence for the player.
pub fn read(bytes: &[u8]) -> Result<SongMidi, String> {
    let smf = Smf::parse(bytes).map_err(|e| format!("not a MIDI file this can read ({e})"))?;
    if smf.header.format == midly::Format::Sequential {
        return Err("a type 2 MIDI file holds separate songs \u{00b7} save it as type 1 and import that".into());
    }
    // Ticks in, ticks out: `raw × num / den`.
    let ppq = Transport::PPQ as u64;
    let (num, den, timecode) = match smf.header.timing {
        Timing::Metrical(per_quarter) if per_quarter.as_int() > 0 => (ppq, u64::from(per_quarter.as_int()), false),
        Timing::Metrical(_) => return Err("the MIDI file says nothing about how long a beat is".into()),
        // Frames and parts of a frame: seconds, laid out at 120 BPM — two
        // quarters a second — since the file has no beats to keep.
        Timing::Timecode(fps, parts) => {
            let per_second = (f64::from(fps.as_f32()) * 100.0).round() as u64 * u64::from(parts.max(1));
            (2 * ppq * 100, per_second, true)
        }
    };
    let scale = Scale { num, den };
    let single = smf.header.format == midly::Format::SingleTrack;
    let mut song = SongMidi { timecode, ..SongMidi::default() };
    for track in &smf.tracks {
        read_track(track, single, scale, &mut song);
    }
    // A frame-timed file's tempo events do not time anything.
    if timecode {
        song.tempos.clear();
    }
    // Until a file says otherwise it plays at 120 in 4/4 — the standard's
    // own rule. A first change part-way in is a change, not the song's
    // start: left alone, the map would slide it back to bar 1.
    if song.tempos.iter().all(|t| t.tick > 0) && !song.tempos.is_empty() {
        song.tempos.insert(0, TempoPoint { tick: 0, centibpm: 12_000, ramp: false });
    }
    if song.meters.iter().all(|m| m.tick > 0) && !song.meters.is_empty() {
        song.meters.insert(0, MeterPoint { tick: 0, sig: Signature::COMMON });
    }
    Ok(song)
}

/// The rescale from the file's ticks to Phosphor's.
#[derive(Clone, Copy)]
struct Scale {
    num: u64,
    den: u64,
}

impl Scale {
    /// The nearest tick, half up. In 128 bits: a long file at a fine
    /// resolution overflows 64 before the division.
    fn at(self, raw: u64) -> i64 {
        let wide = u128::from(raw) * u128::from(self.num) + u128::from(self.den) / 2;
        i64::try_from(wide / u128::from(self.den)).unwrap_or(i64::MAX)
    }
}

/// One channel of one MIDI track, while it is being read.
#[derive(Default)]
struct Voice {
    program: Option<u8>,
    /// Notes struck and not yet let go: `(key, at, velocity)`, oldest
    /// first, so two strikes of one key end in the order they began.
    held: Vec<(u8, i64, u8)>,
    notes: Vec<NoteSnapshot>,
    controls: Vec<ClipEvent>,
    /// Each key's pressure, until the notes it pressed are all known.
    pressure: Vec<ClipEvent>,
}

impl Voice {
    fn take(&mut self, tick: i64, message: MidiMessage, left_out: &mut LeftOut) {
        match message {
            MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                self.held.push((key.as_int(), tick, vel.as_int()));
            }
            // A strike at velocity zero is a release: every keyboard that
            // runs notes together sends them that way.
            MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                if let Some(at) = self.held.iter().position(|h| h.0 == key.as_int()) {
                    let (key, start, velocity) = self.held.remove(at);
                    self.notes.push(note(key, velocity, start, tick));
                }
            }
            MidiMessage::Controller { controller, value } if plays(controller.as_int()) => {
                self.controls.push(ClipEvent::new(tick, 0xB0, controller.as_int(), value.as_int()));
            }
            MidiMessage::PitchBend { bend } => {
                let raw = bend.0.as_int();
                self.controls.push(ClipEvent::new(tick, 0xE0, (raw & 0x7F) as u8, (raw >> 7) as u8));
            }
            MidiMessage::ChannelAftertouch { vel } => {
                self.controls.push(ClipEvent::new(tick, 0xD0, vel.as_int(), 0));
            }
            // A key's own pressure, given to its note when the track ends.
            MidiMessage::Aftertouch { key, vel } => {
                self.pressure.push(ClipEvent::new(tick, 0xA0, key.as_int(), vel.as_int()));
            }
            MidiMessage::ProgramChange { program } => match self.program {
                None => self.program = Some(program.as_int()),
                Some(first) if first != program.as_int() => left_out.program_changes += 1,
                Some(_) => {}
            },
            // The controllers `plays` turns away: nothing in the rack
            // answers them.
            _ => {}
        }
    }

    /// Let go of whatever is still held when the track ends, and give each
    /// key's pressure to the note it pressed.
    fn finish(&mut self, end: i64) {
        for (key, start, velocity) in std::mem::take(&mut self.held) {
            self.notes.push(note(key, velocity, start, end));
        }
        self.notes.sort_by_key(|n| (n.start_tick, n.note));
        phosphor_core::note_pressure::attach(&mut self.notes, self.pressure.iter());
        self.pressure.clear();
    }
}

fn note(key: u8, velocity: u8, start: i64, end: i64) -> NoteSnapshot {
    NoteSnapshot::new(key, velocity, start, (end - start).max(1))
}

/// Whether a controller is music a clip keeps. Bank select and the RPN and
/// NRPN machinery (data entry included) set up a synth Phosphor is not,
/// and 120 to 127 are channel-mode messages — all notes off and the like —
/// that a clip has no use for.
fn plays(controller: u8) -> bool {
    !matches!(controller, 0 | 32 | 6 | 38 | 96..=101 | 120..=127)
}

/// A name from the file's bytes: UTF-8 when it is, Latin-1 otherwise (what
/// older files are written in), trimmed. `None` when nothing is left.
fn text(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes)
        .map_or_else(|_| bytes.iter().map(|&b| char::from(b)).collect(), str::to_owned);
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn read_track(events: &[TrackEvent<'_>], single: bool, scale: Scale, song: &mut SongMidi) {
    let mut raw = 0u64;
    let mut name = None;
    let mut instrument = None;
    let mut voices: [Option<Voice>; 16] = Default::default();
    for event in events {
        raw += u64::from(event.delta.as_int());
        let tick = scale.at(raw);
        match event.kind {
            TrackEventKind::Midi { channel, message } => {
                voices[usize::from(channel.as_int())].get_or_insert_with(Voice::default).take(tick, message, &mut song.left_out);
            }
            // A type 0 file's one track is named after the song, which is
            // no name for any one part of it.
            TrackEventKind::Meta(MetaMessage::TrackName(bytes)) if name.is_none() && !single => name = text(bytes),
            TrackEventKind::Meta(MetaMessage::InstrumentName(bytes)) if instrument.is_none() => instrument = text(bytes),
            TrackEventKind::Meta(MetaMessage::Tempo(micros)) => {
                song.tempos.push(TempoPoint { tick, centibpm: flip_tempo(micros.as_int()), ramp: false });
            }
            TrackEventKind::Meta(MetaMessage::TimeSignature(num, den_pow, _, _)) => {
                match 1u8.checked_shl(u32::from(den_pow)).and_then(|den| Signature::new(num, den)) {
                    Some(sig) => song.meters.push(MeterPoint { tick, sig }),
                    None => song.left_out.signatures += 1,
                }
            }
            _ => {}
        }
    }
    let end = scale.at(raw);
    let playing = voices.iter().flatten().filter(|v| !v.notes.is_empty() || !v.held.is_empty()).count();
    for (channel, voice) in voices.iter_mut().enumerate() {
        let Some(voice) = voice else { continue };
        voice.finish(end);
        if voice.notes.is_empty() {
            if !voice.controls.is_empty() {
                song.left_out.silent_parts += 1;
            }
            continue;
        }
        song.parts.push(Part {
            name: name.clone().or_else(|| instrument.clone()),
            channel: channel as u8,
            program: voice.program,
            shares_track: playing > 1,
            notes: std::mem::take(&mut voice.notes),
            controls: std::mem::take(&mut voice.controls),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file, byte by byte, the way a hardware sequencer writes one:
    /// running status throughout and releases as strikes at velocity zero.
    fn hand_written_type0() -> Vec<u8> {
        let mut track = vec![
            0x00, 0xFF, 0x03, 0x04, b's', b'o', b'n', b'g', // track name: the song's
            0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20, // 500,000 µs: 120 BPM
            0x00, 0xFF, 0x58, 0x04, 0x06, 0x03, 0x18, 0x08, // 6/8
            0x00, 0xC0, 0x00, // piano on channel 1
            0x00, 0x90, 0x3C, 0x64, // C4 on
            0x60, 0x3C, 0x00, // 96 ticks later, off — running status
            0x00, 0x40, 0x50, // E4 on, running status still
            0x60, 0x40, 0x00, // off
            0x00, 0x99, 0x24, 0x7F, // a kick on channel 10
            0x30, 0x24, 0x00, // off, running status on the new channel
            0x00, 0xFF, 0x2F, 0x00, // end of track
        ];
        let mut bytes = b"MThd".to_vec();
        bytes.extend_from_slice(&[0, 0, 0, 6, 0, 0, 0, 1, 0, 96]); // type 0, one track, 96 PPQ
        bytes.extend_from_slice(b"MTrk");
        bytes.extend_from_slice(&(track.len() as u32).to_be_bytes());
        bytes.append(&mut track);
        bytes
    }

    #[test]
    fn running_status_and_a_96_ppq_type_0_file_read_by_channel() {
        let song = read(&hand_written_type0()).unwrap();
        assert_eq!(song.tempos, vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }]);
        assert_eq!(song.meters, vec![MeterPoint { tick: 0, sig: Signature { num: 6, den: 8 } }]);
        assert_eq!(song.parts.len(), 2);
        let piano = &song.parts[0];
        assert_eq!((piano.channel, piano.program, piano.name.as_deref()), (0, Some(0), None), "a type 0 track's name is the song's");
        assert!(piano.shares_track);
        let at = |n: &NoteSnapshot| (n.note, n.start_tick, n.duration_ticks, n.velocity);
        assert_eq!(piano.notes.iter().map(at).collect::<Vec<_>>(), vec![(60, 0, 960, 100), (64, 960, 960, 80)]);
        let drums = &song.parts[1];
        assert_eq!((drums.channel, drums.program), (9, None));
        assert_eq!(drums.notes.iter().map(at).collect::<Vec<_>>(), vec![(36, 1920, 480, 127)]);
    }

    /// Every prefix of a good file either reads or says why it cannot —
    /// never a panic.
    #[test]
    fn a_cut_short_file_is_a_sentence_not_a_crash() {
        let whole = hand_written_type0();
        for len in 0..whole.len() {
            let _ = read(&whole[..len]);
        }
        assert!(read(b"RIFF....WAVEfmt ").unwrap_err().starts_with("not a MIDI file"));
    }

    /// Built with the writer for everything else: the header's type and
    /// timing, written by hand where the writer would not.
    fn smf(format: midly::Format, timing: Timing, tracks: Vec<Vec<TrackEvent<'static>>>) -> Vec<u8> {
        let mut file = Smf::new(midly::Header::new(format, timing));
        file.tracks = tracks;
        let mut bytes = Vec::new();
        file.write_std(&mut bytes).unwrap();
        bytes
    }

    fn ev(delta: u32, kind: TrackEventKind<'static>) -> TrackEvent<'static> {
        TrackEvent { delta: delta.into(), kind }
    }

    fn midi(channel: u8, message: MidiMessage) -> TrackEventKind<'static> {
        TrackEventKind::Midi { channel: channel.into(), message }
    }

    fn on(key: u8, vel: u8) -> MidiMessage {
        MidiMessage::NoteOn { key: key.into(), vel: vel.into() }
    }

    fn off(key: u8) -> MidiMessage {
        MidiMessage::NoteOff { key: key.into(), vel: 64.into() }
    }

    /// The same key struck twice before either is let go ends first-in,
    /// first-out; a note never let go ends with its track; 480 PPQ ticks
    /// round to the nearest of Phosphor's.
    #[test]
    fn overlapping_strikes_pair_in_order_and_odd_ticks_round() {
        let track = vec![
            ev(0, TrackEventKind::Meta(MetaMessage::TrackName(b"lead"))),
            ev(0, midi(2, on(60, 90))),
            ev(1, midi(2, on(60, 70))), // one tick of 480: two of 960
            ev(479, midi(2, off(60))),
            ev(480, midi(2, off(60))),
            ev(0, midi(2, on(67, 50))),
            ev(240, TrackEventKind::Meta(MetaMessage::EndOfTrack)),
        ];
        let song = read(&smf(midly::Format::Parallel, Timing::Metrical(480.into()), vec![track])).unwrap();
        let part = &song.parts[0];
        assert_eq!((part.name.as_deref(), part.channel, part.shares_track), (Some("lead"), 2, false));
        let at = |n: &NoteSnapshot| (n.note, n.start_tick, n.duration_ticks, n.velocity);
        assert_eq!(
            part.notes.iter().map(at).collect::<Vec<_>>(),
            vec![(60, 0, 960, 90), (60, 2, 1918, 70), (67, 1920, 480, 50)]
        );
        assert_eq!(Scale { num: 960, den: 7 }.at(1), 137, "137.14 rounds down");
        assert_eq!(Scale { num: 960, den: 64 }.at(1), 15, "15 exactly");
        assert_eq!(Scale { num: 3, den: 2 }.at(1), 2, "a half rounds up");
    }

    /// Bend, pressure and the controllers that are music come in on channel
    /// 0; bank select, RPNs and mode messages do not; a second program is
    /// counted, not used; a channel of nothing but controllers is counted.
    #[test]
    fn controls_keep_the_music_and_count_the_rest() {
        let cc = |c: u8, v: u8| MidiMessage::Controller { controller: c.into(), value: v.into() };
        let track = vec![
            ev(0, midi(4, MidiMessage::ProgramChange { program: 33.into() })),
            ev(0, midi(4, cc(0, 1))),
            ev(0, midi(4, cc(101, 0))),
            ev(0, midi(4, cc(6, 12))),
            ev(0, midi(4, on(40, 100))),
            ev(10, midi(4, cc(1, 64))),
            ev(10, midi(4, MidiMessage::PitchBend { bend: midly::PitchBend::from_int(-8192) })),
            ev(10, midi(4, MidiMessage::ChannelAftertouch { vel: 99.into() })),
            ev(10, midi(4, MidiMessage::Aftertouch { key: 40.into(), vel: 20.into() })),
            ev(10, midi(4, cc(123, 0))),
            ev(10, midi(4, MidiMessage::ProgramChange { program: 34.into() })),
            ev(10, midi(4, off(40))),
            ev(0, midi(5, cc(7, 100))),
        ];
        let song = read(&smf(midly::Format::Parallel, Timing::Metrical(960.into()), vec![track])).unwrap();
        assert_eq!(song.parts.len(), 1);
        let part = &song.parts[0];
        assert_eq!(part.program, Some(33));
        assert!(!part.shares_track, "a channel of controllers alone is not a part");
        assert_eq!(
            part.controls,
            vec![
                ClipEvent::new(10, 0xB0, 1, 64),
                ClipEvent::new(20, 0xE0, 0, 0),
                ClipEvent::new(30, 0xD0, 99, 0),
            ]
        );
        // The key's own pressure is on the note it pressed.
        assert_eq!(part.notes[0].pressure.points(), &[(40, 20)]);
        assert_eq!(song.left_out, LeftOut { program_changes: 1, silent_parts: 1, signatures: 0 });
    }

    #[test]
    fn type_2_and_an_uncountable_signature_are_said_in_words() {
        let end = vec![ev(0, TrackEventKind::Meta(MetaMessage::EndOfTrack))];
        let two = smf(midly::Format::Sequential, Timing::Metrical(96.into()), vec![end.clone(), end]);
        assert!(read(&two).unwrap_err().contains("type 2"));
        let odd = vec![
            ev(0, TrackEventKind::Meta(MetaMessage::TimeSignature(3, 5, 24, 8))), // 3/32
            ev(0, TrackEventKind::Meta(MetaMessage::TimeSignature(7, 3, 24, 8))), // 7/8
        ];
        let song = read(&smf(midly::Format::Parallel, Timing::Metrical(96.into()), vec![odd])).unwrap();
        assert_eq!(song.meters, vec![MeterPoint { tick: 0, sig: Signature { num: 7, den: 8 } }]);
        assert_eq!(song.left_out.signatures, 1);
    }

    /// A frame-timed file is laid out at 120 BPM: 25 frames of 40 parts
    /// is a second, which is two quarters.
    #[test]
    fn a_timecode_file_is_laid_out_at_120() {
        let track = vec![
            ev(0, TrackEventKind::Meta(MetaMessage::Tempo(1_000_000.into()))),
            ev(0, midi(0, on(60, 100))),
            ev(1000, midi(0, off(60))),
        ];
        let song = read(&smf(midly::Format::Parallel, Timing::Timecode(midly::Fps::Fps25, 40), vec![track])).unwrap();
        assert!(song.timecode);
        assert!(song.tempos.is_empty());
        assert_eq!(song.parts[0].notes[0].duration_ticks, 1920);
    }

    /// A file whose first tempo and signature come part-way in plays at
    /// 120 in 4/4 until then, as the standard says, rather than having its
    /// change slid back to the top.
    #[test]
    fn a_late_first_change_keeps_the_standard_start() {
        let track = vec![
            ev(960, TrackEventKind::Meta(MetaMessage::Tempo(625_000.into()))),
            ev(0, TrackEventKind::Meta(MetaMessage::TimeSignature(3, 2, 24, 8))),
        ];
        let song = read(&smf(midly::Format::Parallel, Timing::Metrical(960.into()), vec![track])).unwrap();
        assert_eq!(
            song.tempos,
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }, TempoPoint { tick: 960, centibpm: 9_600, ramp: false }]
        );
        assert_eq!(song.meters, vec![MeterPoint { tick: 0, sig: Signature::COMMON }, MeterPoint { tick: 960, sig: Signature { num: 3, den: 4 } }]);
    }

    #[test]
    fn names_read_as_utf8_or_latin1() {
        assert_eq!(text("Café".as_bytes()).as_deref(), Some("Café"));
        assert_eq!(text(&[b'C', b'a', b'f', 0xE9]).as_deref(), Some("Café"));
        assert_eq!(text(b"  \0 "), None);
        assert_eq!(flip_tempo(500_000), 12_000);
        assert_eq!(flip_tempo(12_000), 500_000);
        assert_eq!(flip_tempo(625_000), 9_600);
        assert_eq!(flip_tempo(1), u32::MAX, "a tempo past counting is held, not wrapped");
    }
}
