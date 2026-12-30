//! The song written out as a Standard MIDI File: type 1, 960 ticks to the
//! quarter (Phosphor's own, so nothing is rounded), a conductor track with
//! the tempo and the signatures, and a named track per instrument.
//!
//! **What is written is what plays.** A clip's events come from
//! [`Clip::events_for_audio`], the one road from a clip to the engine, so a
//! muted note is left out and a recorded bend is in. A running sequencer is
//! compiled by the generator the audio thread runs and repeated across the
//! song from its top, the way the song plays it. Mute and solo are honoured
//! as the audio export honours them: a track you cannot hear is not in the
//! file. What cannot be written is counted on the result rather than
//! dropped in silence — a stopped pattern, a track whose MIDI effects
//! change what it plays. A track following the chord track is written as
//! it follows.
//!
//! **Ramps.** MIDI has no tempo ramp, so a ramp is written as a step a
//! quarter note, each step the average tempo of its quarter: every beat of
//! the ramp lands in another application exactly when it lands here.

use std::path::{Path, PathBuf};

use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use phosphor_core::chord_map::ChordMap;
use phosphor_core::clip::{control_stream, same_tick_order, ClipEvent};
use phosphor_core::project::TrackKind;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;

use super::{counted, flip_tempo, gm, DRUM_CHANNEL};
use crate::render::Span;
use crate::state::{InstrumentType, TrackState};

const PPQ: i64 = Transport::PPQ;

/// What an export wrote, for the result card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MidiSummary {
    /// Instrument tracks written — the conductor track not counted.
    pub tracks: usize,
    pub notes: usize,
    /// Sequencers that hold a pattern but are stopped, so play nothing.
    pub stopped_patterns: usize,
    /// Tracks whose MIDI effects change what they play; their own notes
    /// were written.
    pub midi_fx_tracks: usize,
    /// More melodic tracks than MIDI has channels: some share one.
    pub shared_channels: bool,
    /// Audio tracks with something on them: sound, which a MIDI file
    /// cannot hold.
    pub audio_tracks: usize,
    /// Some notes were left to chance: the file holds the first pass.
    pub chance: bool,
}

impl MidiSummary {
    /// The card's lines after the file's name, the length first. Each fits
    /// the card on the smallest screen: 52 columns.
    #[must_use]
    pub fn lines(&self, length: String) -> Vec<String> {
        let mut lines = vec![format!(
            "{length} \u{00b7} {} \u{00b7} {}",
            counted(self.tracks, "track", "tracks"),
            counted(self.notes, "note", "notes")
        )];
        if self.stopped_patterns > 0 {
            let them = if self.stopped_patterns == 1 { "it" } else { "them" };
            lines.push(format!(
                "{} left out \u{00b7} start {them} first",
                counted(self.stopped_patterns, "stopped pattern", "stopped patterns")
            ));
        }
        if self.midi_fx_tracks > 0 {
            lines.push(format!(
                "{} MIDI effects not printed \u{00b7} c prints them",
                counted(self.midi_fx_tracks, "track's", "tracks'")
            ));
        }
        if self.audio_tracks > 0 {
            lines.push(format!(
                "{} left out \u{00b7} a .mid holds notes only",
                counted(self.audio_tracks, "audio track", "audio tracks")
            ));
        }
        if self.shared_channels {
            lines.push("more than 15 tracks \u{00b7} some share a MIDI channel".into());
        }
        if self.chance {
            lines.push("chance notes written as the first pass plays".into());
        }
        lines
    }
}

/// One instrument track on its way out.
struct Lane {
    name: String,
    channel: u8,
    /// `None` for a sampler: it plays whatever is on its pads, which no
    /// General MIDI program names, and program 0 would tell the next
    /// application "piano".
    program: Option<u8>,
    /// In ticks from the start of the span, channel nibble clear.
    events: Vec<ClipEvent>,
}

/// The song — `tracks` under `map` — from `span.start` to `span.end`, as
/// the bytes of a MIDI file whose conductor track is named `title`.
#[must_use]
pub fn song_to_midi(
    tracks: &[TrackState],
    map: &TempoMap,
    chords: &ChordMap,
    span: Span,
    title: &str,
) -> (Vec<u8>, MidiSummary) {
    // What the render would play is what the file holds: mute and solo by
    // the engine's rule, a group's included.
    let audible = tracks
        .iter()
        .enumerate()
        .filter(|&(i, t)| t.kind == TrackKind::Instrument && crate::state::groups::heard(tracks, i));

    let mut summary = MidiSummary {
        audio_tracks: tracks.iter().filter(|t| t.is_audio() && t.clips.iter().any(|c| c.sounds())).count(),
        ..MidiSummary::default()
    };
    let mut lanes = Vec::new();
    let mut melodic = 0usize;
    for (index, track) in audible {
        let dice = phosphor_core::chance::Dice::first_pass(track.seat(index));
        let Played { mut events, stopped, rolled } = played(track, (map, chords), span, dice);
        summary.stopped_patterns += usize::from(stopped);
        summary.chance |= rolled;
        if events.is_empty() {
            continue;
        }
        if track.midi_fx.iter().any(crate::state::MidiFxInstance::is_active) {
            summary.midi_fx_tracks += 1;
        }
        let instrument = track.instrument_type.unwrap_or(InstrumentType::Synth);
        if let Some(kit) = track.drum_kit() {
            as_gm_drums(&mut events, kit);
        }
        let channel = if instrument == InstrumentType::DrumRack {
            DRUM_CHANNEL
        } else {
            melodic += 1;
            melodic_channel(melodic - 1)
        };
        summary.notes += events.iter().filter(|e| e.status == 0x90).count();
        let program = (instrument != InstrumentType::Sampler).then(|| gm::program_for(instrument, &track.synth_params));
        lanes.push(Lane { name: track.name.clone(), channel, program, events });
    }
    summary.tracks = lanes.len();
    summary.shared_channels = melodic > MELODIC_CHANNELS;

    let length = span.end - span.start;
    let mut file = Smf::new(Header::new(Format::Parallel, Timing::Metrical((PPQ as u16).into())));
    file.tracks.push(conductor(map, span, title.as_bytes()));
    for lane in &lanes {
        file.tracks.push(instrument_track(lane, length));
    }
    let mut bytes = Vec::new();
    // Writing into memory: the only failure is a track too long for the
    // format, which a song is not.
    let _ = file.write_std(&mut bytes);
    (bytes, summary)
}

/// Write `bytes` to `path` whole or not at all.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    crate::safe_file::write(path, bytes)?;
    Ok(path.to_path_buf())
}

/// A drum part on `kit` as General MIDI drums, so another program plays the
/// kick as a kick: each note the kit names a role for goes out on that
/// role's General MIDI note, and every other note as it is. Nothing moves on
/// a kit already laid out that way.
fn as_gm_drums(events: &mut [ClipEvent], kit: phosphor_dsp::drum_rack::DrumKit) {
    if kit.is_gm() {
        return;
    }
    for e in events.iter_mut().filter(|e| matches!(e.status & 0xF0, 0x80 | 0x90 | 0xA0)) {
        e.data1 = kit.to_gm(e.data1);
    }
}

/// How many channels the melodic tracks have: all sixteen but the drums'.
const MELODIC_CHANNELS: usize = 15;

/// The `n`th melodic track's channel, from zero, stepping over the drums'
/// and going round once they are all taken.
fn melodic_channel(n: usize) -> u8 {
    let channel = (n % MELODIC_CHANNELS) as u8;
    if channel >= DRUM_CHANNEL { channel + 1 } else { channel }
}

/// What a track plays within `span`, from the span's start, and whether
/// it has a stopped pattern that would have played something.
///
/// Each clip is fitted to the span the way a render fits it
/// ([`crate::render::fit_to_span`]), so a pad held into the brace is in
/// the file of the brace as it is in its audio. Chance is thrown with
/// `dice` — the first time through, which is what a render plays too.
fn played(track: &TrackState, (map, chords): (&TempoMap, &ChordMap), span: Span, dice: phosphor_core::chance::Dice) -> Played {
    let mut events: Vec<ClipEvent> = Vec::new();
    let mut rolled = false;
    for clip in &track.clips {
        let mut fitted = clip.clone();
        rolled |= crate::chance::left_to_chance(&fitted.notes) > 0;
        crate::render::fit_to_span(&mut fitted, span, dice.seat);
        phosphor_core::chance::first_pass(&mut fitted.notes, dice.seat, clip.start_tick);
        events.extend(fitted.events_for_audio(map).into_iter().map(|e| ClipEvent { tick: e.tick + clip.start_tick, ..e }));
    }
    let mut stopped = false;
    if let Some(sequencer) = track.sequencer.as_deref() {
        use crate::sequencer::compile::compile_pass;
        let (carried, length) = compile_pass(sequencer, 0, None);
        if !sequencer.is_playing() {
            stopped = !carried.is_empty();
        } else if length > 0 {
            rolled |= carried.iter().any(|e| e.chance < phosphor_core::chance::ALWAYS);
            // From the top of the song, the way the engine lays it out, to
            // the end of the span; the cut below takes what is before it.
            // Each time through is compiled where it plays, so its steps
            // throw the dice the song throws there.
            let mut origin = 0;
            while origin < span.end {
                let (pass, _) = compile_pass(sequencer, origin, Some(dice));
                events.extend(pass.into_iter().map(phosphor_core::pattern::PatternEvent::to_clip_event));
                origin += length;
            }
        }
    }
    events.sort_by_key(|e| (e.tick, same_tick_order(e.status)));
    // Chord follow is written as it plays: the same stage, in ticks, over
    // the song's own positions.
    let events = crate::state::follow_clip_events(&events, track.engine_follow(), chords, 0);
    Played { events: cut(&events, span), stopped, rolled }
}

/// What one track plays into the file.
struct Played {
    events: Vec<ClipEvent>,
    /// It has a stopped pattern that would have played something.
    stopped: bool,
    /// Some of its notes were left to chance, and thrown as the first pass.
    rolled: bool,
}

/// `events`, sorted, within `span` and moved to start at its start; every
/// status loses its channel.
///
/// What the span begins in the middle of comes in at its start, as it is
/// heard there: a note struck before it and still held is struck at the
/// start (a clip's notes arrive already fitted; this does the same for a
/// pattern's), and each controller, the bend and the channel's pressure
/// take the last value they were given before it. A note still sounding at the end
/// is let go there.
fn cut(events: &[ClipEvent], span: Span) -> Vec<ClipEvent> {
    let inside = |tick: i64| tick >= span.start && tick < span.end;
    let from_start = |e: &ClipEvent, tick: i64, kind: u8| ClipEvent { tick: tick - span.start, status: kind, ..*e };
    let mut held = [0u32; 128];
    // Strikes before the span, oldest first, waiting for their releases.
    let mut early: Vec<ClipEvent> = Vec::new();
    let mut chased: Vec<ClipEvent> = Vec::new();
    let mut out = Vec::with_capacity(events.len());
    for e in events {
        let kind = e.status & 0xF0;
        let key = usize::from(e.data1 & 0x7F);
        match kind {
            0x90 if e.tick < span.start => early.push(*e),
            0x90 if inside(e.tick) => {
                held[key] += 1;
                out.push(from_start(e, e.tick, kind));
            }
            // A release goes to the oldest strike of its key, as a player's
            // keyboard pairs them: one from before the span first.
            0x80 => {
                if let Some(at) = early.iter().position(|on| on.data1 == e.data1) {
                    let on = early.remove(at);
                    if e.tick > span.start {
                        out.push(from_start(&on, span.start, 0x90));
                        out.push(from_start(e, e.tick.min(span.end), kind));
                    }
                } else if held[key] > 0 {
                    held[key] -= 1;
                    out.push(from_start(e, e.tick.min(span.end), kind));
                }
            }
            0x90 => {}
            // A key's pressure is chased with its note, which a clip's
            // fitting already moved onto the start (see
            // `NotePressure::events`); one left before the span presses a
            // note that has ended.
            0xA0 if e.tick < span.start => {}
            _ if e.tick < span.start => {
                let stream = control_stream(e);
                chased.retain(|c| control_stream(c) != stream);
                chased.push(*e);
            }
            _ if inside(e.tick) => out.push(from_start(e, e.tick, kind)),
            _ => {}
        }
    }
    for (key, &count) in held.iter().enumerate() {
        for _ in 0..count {
            out.push(ClipEvent::note_off(span.end - span.start, key as u8));
        }
    }
    out.extend(chased.iter().map(|e| from_start(e, span.start, e.status & 0xF0)));
    out.sort_by_key(|e| (e.tick, same_tick_order(e.status)));
    out
}

/// The conductor track: the song's name, then its tempo and signatures as
/// they stand at the span's start and as they change inside it.
fn conductor<'a>(map: &TempoMap, span: Span, title: &'a [u8]) -> Vec<TrackEvent<'a>> {
    let mut events = vec![(0, TrackEventKind::Meta(MetaMessage::TrackName(title)))];
    for (tick, micros) in in_span(&tempo_steps(map), span) {
        events.push((tick, TrackEventKind::Meta(MetaMessage::Tempo(micros.into()))));
    }
    let meters: Vec<(i64, (u8, u8))> = map.meters().iter().map(|m| (m.tick, (m.sig.num, m.sig.den))).collect();
    for (tick, (num, den)) in in_span(&meters, span) {
        let den_pow = den.trailing_zeros() as u8;
        events.push((tick, TrackEventKind::Meta(MetaMessage::TimeSignature(num, den_pow, 24, 8))));
    }
    timed(events, span.end - span.start)
}

/// Every tempo the map plays, as `(tick, microseconds a quarter)`: a jump
/// once, a ramp a step a quarter — each step the average of its quarter,
/// worked out from the map's own clock, so the beats land where they land
/// here.
fn tempo_steps(map: &TempoMap) -> Vec<(i64, u32)> {
    let points = map.tempos();
    let mut steps = Vec::new();
    for (i, point) in points.iter().enumerate() {
        match points.get(i + 1) {
            Some(next) if point.ramp => {
                let mut tick = point.tick;
                while tick < next.tick {
                    let end = (tick + PPQ).min(next.tick);
                    let seconds = map.seconds_at(end) - map.seconds_at(tick);
                    let micros = seconds * 1e6 * PPQ as f64 / (end - tick) as f64;
                    steps.push((tick, micros.round() as u32));
                    tick = end;
                }
            }
            _ => steps.push((point.tick, flip_tempo(point.centibpm))),
        }
    }
    steps
}

/// The points of a map that matter to `span`, moved to start at its start:
/// the one in force there, at tick 0, and every one after it inside.
fn in_span<T: Copy>(points: &[(i64, T)], span: Span) -> Vec<(i64, T)> {
    let first = points.iter().rposition(|p| p.0 <= span.start).unwrap_or(0);
    points[first..]
        .iter()
        .enumerate()
        .filter(|(i, p)| *i == 0 || p.0 < span.end)
        .map(|(_, &(tick, value))| ((tick - span.start).max(0), value))
        .collect()
}

/// One instrument's track: its name, its program, its events.
fn instrument_track(lane: &Lane, length: i64) -> Vec<TrackEvent<'_>> {
    let channel = lane.channel.into();
    let mut events = vec![(0, TrackEventKind::Meta(MetaMessage::TrackName(lane.name.as_bytes())))];
    if let Some(program) = lane.program {
        events.push((0, TrackEventKind::Midi { channel, message: MidiMessage::ProgramChange { program: program.into() } }));
    }
    for e in &lane.events {
        let message = match e.status {
            0x90 => MidiMessage::NoteOn { key: e.data1.into(), vel: e.data2.into() },
            0x80 => MidiMessage::NoteOff { key: e.data1.into(), vel: 64.into() },
            0xB0 => MidiMessage::Controller { controller: e.data1.into(), value: e.data2.into() },
            0xE0 => MidiMessage::PitchBend { bend: midly::PitchBend((u16::from(e.data1 & 0x7F) | u16::from(e.data2 & 0x7F) << 7).into()) },
            0xD0 => MidiMessage::ChannelAftertouch { vel: e.data1.into() },
            0xA0 => MidiMessage::Aftertouch { key: e.data1.into(), vel: e.data2.into() },
            _ => continue,
        };
        events.push((e.tick, TrackEventKind::Midi { channel, message }));
    }
    timed(events, length)
}

/// Events at ticks into a track of deltas, ended at `length` (or the last
/// event, if later). The sort is stable: events on one tick keep the order
/// they were given in.
fn timed(mut events: Vec<(i64, TrackEventKind<'_>)>, length: i64) -> Vec<TrackEvent<'_>> {
    events.sort_by_key(|e| e.0);
    let mut out = Vec::with_capacity(events.len() + 1);
    let mut now = 0i64;
    for (tick, kind) in events {
        out.push(TrackEvent { delta: delta(tick - now), kind });
        now = tick;
    }
    out.push(TrackEvent { delta: delta(length - now), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
    out
}

fn delta(ticks: i64) -> midly::num::u28 {
    (ticks.clamp(0, (1 << 28) - 1) as u32).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi_file::{import, read};
    use crate::state::Clip;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::note_pressure::NotePressure;
    use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};

    const BAR: i64 = 4 * PPQ;

    fn note(note: u8, start: i64, len: i64) -> NoteSnapshot {
        NoteSnapshot::new(note, 90, start, len)
    }

    fn track(name: &str, instrument: InstrumentType, clips: Vec<Clip>) -> TrackState {
        let mut track = TrackState::new(name, 0, false, TrackKind::Instrument, clips);
        track.instrument_type = Some(instrument);
        track.synth_params = crate::preset::defaults(instrument);
        track
    }

    fn whole(end: i64) -> Span {
        Span { start: 0, end, tail: true }
    }

    fn notes_of(bytes: &[u8]) -> Vec<Vec<(i64, u8)>> {
        read::read(bytes).unwrap().parts.iter().map(|p| p.notes.iter().map(|n| (n.start_tick, n.note)).collect()).collect()
    }

    /// Notes left to chance — a clip's, and a running pattern's — are
    /// written as the song plays them the first time through, thrown for
    /// the track's seat, and the card says so.
    #[test]
    fn chance_notes_are_written_as_the_first_pass_plays() {
        use phosphor_core::chance::{plays, Dice};
        let notes: Vec<NoteSnapshot> =
            (0..16).map(|i| NoteSnapshot { chance: 50, ..note(60 + i as u8, i * 240, 120) }).collect();
        let keys = track("keys", InstrumentType::Synth, vec![Clip::of_notes(BAR, BAR, notes.clone())]);
        use crate::sequencer::ops::{dispatch, SeqOp};
        let mut drums = crate::sequencer::tests::drum_track();
        for step in 0..16u8 {
            dispatch(&mut drums, SeqOp::SelectStep(step));
            dispatch(&mut drums, SeqOp::ToggleStep);
            if step % 2 == 0 {
                // 100 → 90 → 75 → 50 → 25.
                (0..4).for_each(|_| { dispatch(&mut drums, SeqOp::StepChanceDown); });
            }
        }
        dispatch(&mut drums, SeqOp::SetPlaying(true));
        let kick = drums.sequencer.as_ref().unwrap().lane().note;
        let mut tracks = vec![keys, drums];
        tracks.extend(crate::state::initial_tracks());

        let (bytes, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(2 * BAR), "t");
        assert!(summary.chance, "the card did not say chance notes were thrown");
        assert!(summary.lines("0:04".into()).iter().any(|l| l.contains("first pass")));
        let parts = notes_of(&bytes);

        let mut first = notes;
        phosphor_core::chance::first_pass(&mut first, 0, BAR);
        let keys_written: Vec<(i64, u8)> = first.iter().map(|n| (BAR + n.start_tick, n.note)).collect();
        assert_eq!(parts[0], keys_written, "the clip's file is not its first pass");
        assert!(!keys_written.is_empty() && keys_written.len() < 16);

        // Both bars of the pattern, each step thrown where it plays.
        let hits: Vec<(i64, u8)> = (0..32)
            .map(|i| i * 240)
            .filter(|&tick| plays(if tick / 240 % 2 == 0 { 25 } else { 100 }, Dice::first_pass(1), tick, kick))
            .map(|tick| (tick, kick))
            .collect();
        assert_eq!(parts[1], hits, "the pattern's file is not what it plays");
    }

    /// Notes, a mod sweep, a bend and pressure; a drum track; a tempo
    /// change and a bar of 3/4 — exported, read back and imported, every
    /// one of them is where it was. And the import exported again is the
    /// same file.
    #[test]
    fn a_song_comes_back_from_its_own_file() {
        let mut keys = Clip::of_notes(BAR, 2 * BAR, vec![note(60, 0, 480), note(64, 480, 960), note(67, BAR, 100)]);
        keys.controls = vec![
            ClipEvent::new(0, 0xB0, 1, 0),
            ClipEvent::new(240, 0xB3, 1, 127), // a channel as recorded
            ClipEvent::new(300, 0xE0, 0x12, 0x50),
            ClipEvent::new(400, 0xD0, 77, 0),
        ];
        let mut drums = track("beat", InstrumentType::DrumRack, vec![Clip::of_notes(0, BAR, vec![note(36, 0, 120), note(38, 960, 120)])]);
        drums.synth_params = crate::factory::find(InstrumentType::DrumRack, "808").unwrap().params;
        let mut tracks = vec![track("keys", InstrumentType::Rhodes, vec![keys]), drums];
        tracks.extend(crate::state::initial_tracks());
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 11_000, ramp: false }, TempoPoint { tick: BAR, centibpm: 9_000, ramp: false }],
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }, MeterPoint { tick: BAR, sig: Signature { num: 3, den: 4 } }],
        );
        let (bytes, summary) = song_to_midi(&tracks, &map, &ChordMap::EMPTY, whole(3 * BAR), "song");
        assert_eq!(summary, MidiSummary { tracks: 2, notes: 5, ..MidiSummary::default() });

        let file = read::read(&bytes).unwrap();
        assert_eq!(file.tempos, map.tempos());
        assert_eq!(file.meters, map.meters());
        let made = import::plan(&file, &crate::state::initial_tracks(), &TempoMap::default(), 0).unwrap();
        assert_eq!(made.tempo.as_ref(), Some(&map));
        let back = &made.tracks;
        assert_eq!((back[0].name.as_str(), back[0].instrument_type), ("keys", Some(InstrumentType::Rhodes)));
        assert_eq!(back[0].clips[0].start_tick, BAR);
        assert_eq!(back[0].clips[0].notes, tracks[0].clips[0].notes);
        let controls: Vec<_> = tracks[0].clips[0].controls.iter().map(|e| ClipEvent { status: e.status & 0xF0, ..*e }).collect();
        assert_eq!(back[0].clips[0].controls, controls);
        assert_eq!(back[1].instrument_type, Some(InstrumentType::DrumRack));
        assert_eq!(crate::factory::index_of(InstrumentType::DrumRack, &back[1].synth_params), Some(0), "the 808 again");
        assert_eq!(back[1].clips[0].notes, tracks[1].clips[0].notes);

        let mut again = back.clone();
        again.extend(crate::state::initial_tracks());
        let (twice, _) = song_to_midi(&again, &map, &ChordMap::EMPTY, whole(3 * BAR), "song");
        assert_eq!(read::read(&twice).unwrap(), file);
    }

    /// A key's pressure goes into the file as poly aftertouch on its note's
    /// key, comes back onto the same note, and the file written from the
    /// import is the same file.
    #[test]
    fn a_notes_key_pressure_comes_back_from_its_own_file() {
        let mut c4 = note(60, 0, 480);
        c4.pressure = NotePressure::from_points(vec![(0, 20), (120, 90), (360, 40)]);
        let mut e4 = note(64, 240, 480);
        e4.pressure = NotePressure::from_points(vec![(0, 64)]);
        let keys = Clip::of_notes(0, BAR, vec![c4, e4]);
        let mut tracks = vec![track("keys", InstrumentType::Rhodes, vec![keys])];
        tracks.extend(crate::state::initial_tracks());
        let (bytes, _) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "song");
        let file = read::read(&bytes).unwrap();
        let made = import::plan(&file, &crate::state::initial_tracks(), &TempoMap::default(), 0).unwrap();
        let back = &made.tracks[0].clips[0];
        assert_eq!(back.notes, tracks[0].clips[0].notes, "the pressure did not come back on its notes");
        assert!(back.controls.is_empty(), "the pressure came back apart from its notes");
        let mut again = made.tracks.clone();
        again.extend(crate::state::initial_tracks());
        let (twice, _) = song_to_midi(&again, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "song");
        assert_eq!(twice, bytes, "the file written from the import is not the file read");
    }

    /// A drum part on a kit laid out its own way goes out as General MIDI
    /// drums: each sound the kit names a job for on that job's General MIDI
    /// note, and a sound with no job on its own note.
    #[test]
    fn a_kit_s_own_notes_go_out_as_general_midi_drums() {
        use phosphor_dsp::drum_rack::{kit_knob, DrumKit, DrumRole, P_KIT};
        let kit = DrumKit::KitPlatinum;
        let roles: Vec<DrumRole> = DrumRole::ALL.into_iter().filter(|&r| kit.role_note(r).is_some()).collect();
        let mut notes: Vec<NoteSnapshot> =
            roles.iter().enumerate().map(|(i, &r)| note(kit.role_note(r).unwrap(), i as i64 * 240, 120)).collect();
        let own = 72;
        assert_eq!(kit.role_of(own), None);
        notes.push(note(own, BAR - 240, 120));
        let mut drums = track("beat", InstrumentType::DrumRack, vec![Clip::of_notes(0, BAR, notes)]);
        drums.synth_params = phosphor_dsp::drum_rack::PARAM_DEFAULTS.to_vec();
        drums.synth_params[P_KIT] = kit_knob(kit.index());
        assert_eq!(drums.drum_kit(), Some(kit));

        let (bytes, _) = song_to_midi(&[drums], &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "song");
        let file = read::read(&bytes).unwrap();
        let mut written: Vec<u8> = file.parts[0].notes.iter().map(|n| n.note).collect();
        written.sort_unstable();
        let mut wanted: Vec<u8> = roles.iter().map(|r| r.gm_note()).chain([own]).collect();
        wanted.sort_unstable();
        assert_eq!(written, wanted);
    }

    /// A deterministic sweep of note sets — every start, length and
    /// velocity the generator reaches — survives the trip unchanged.
    #[test]
    fn note_sets_survive_the_trip() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = |below: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % below
        };
        for _ in 0..40 {
            let count = 1 + next(30) as usize;
            let mut notes: Vec<NoteSnapshot> = (0..count)
                .map(|_| NoteSnapshot {
                    note: next(128) as u8,
                    velocity: 1 + next(127) as u8,
                    start_tick: next(4 * BAR as u64 - 2) as i64,
                    duration_ticks: 1 + next(PPQ as u64) as i64,
                    muted: false,
                    chance: 100,
                    pressure: NotePressure::NONE,
                    played: phosphor_core::clip::Played::NONE,
                })
                .collect();
            // Inside the clip, so the engine's own trim at the clip's end
            // does not shorten any of them.
            for n in &mut notes {
                n.duration_ticks = n.duration_ticks.min(5 * BAR - 1 - n.start_tick);
            }
            notes.sort_by_key(|n| (n.start_tick, n.note, n.velocity));
            let mut tracks = vec![track("t", InstrumentType::Synth, vec![Clip::of_notes(0, 5 * BAR, notes.clone())])];
            tracks.extend(crate::state::initial_tracks());
            let (bytes, _) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(5 * BAR), "t");
            let back = read::read(&bytes).unwrap();
            let mut got = back.parts[0].notes.clone();
            got.sort_by_key(|n| (n.start_tick, n.note, n.velocity));
            // Same key overlapping itself pairs first-in first-out either
            // way, so the set of (start, key, velocity) is what is kept.
            let key = |n: &NoteSnapshot| (n.start_tick, n.note, n.velocity);
            assert_eq!(got.iter().map(key).collect::<Vec<_>>(), notes.iter().map(key).collect::<Vec<_>>());
        }
    }

    /// The brace, as its render plays it: a note held into it is struck at
    /// its start with what is left of it, one still ringing at its end is
    /// let go one tick short of it, and the file starts at the brace. The
    /// mod wheel and the bend come in at the values they had there.
    #[test]
    fn the_brace_cuts_the_file_and_carries_in_what_is_held() {
        let mut clip = Clip::of_notes(0, 4 * BAR, vec![note(60, 0, 2 * BAR), note(62, BAR, 960), note(64, 2 * BAR - 480, 960), note(65, 0, 480)]);
        clip.controls = vec![
            ClipEvent::new(10, 0xB0, 1, 20),
            ClipEvent::new(20, 0xB0, 1, 90),
            ClipEvent::new(30, 0xE0, 0, 70),
            ClipEvent::new(BAR + 5, 0xB0, 1, 100),
        ];
        let mut tracks = vec![track("t", InstrumentType::Synth, vec![clip])];
        tracks.extend(crate::state::initial_tracks());
        let (bytes, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, Span { start: BAR, end: 2 * BAR, tail: false }, "t");
        assert_eq!(summary.notes, 3);
        let file = read::read(&bytes).unwrap();
        let got: Vec<_> = file.parts[0].notes.iter().map(|n| (n.note, n.start_tick, n.duration_ticks)).collect();
        assert_eq!(got, vec![(60, 0, BAR - 1), (62, 0, 960), (64, BAR - 480, 479)]);
        assert_eq!(
            file.parts[0].controls,
            vec![
                ClipEvent::new(0, 0xB0, 1, 90),
                ClipEvent::new(0, 0xE0, 0, 70),
                ClipEvent::new(5, 0xB0, 1, 100),
            ]
        );
    }

    /// A pattern's note held into the span is struck at its start, as a
    /// clip's is; one released before the span is not there at all.
    #[test]
    fn a_patterns_held_note_is_carried_in() {
        let on = |tick, key| ClipEvent::new(tick, 0x90, key, 99);
        let off = |tick, key| ClipEvent::note_off(tick, key);
        let span = Span { start: BAR, end: 2 * BAR, tail: false };
        let got = cut(&[on(BAR - 100, 70), on(BAR - 50, 72), off(BAR - 10, 72), off(BAR + 200, 70)], span);
        assert_eq!(got, vec![on(0, 70), off(200, 70)]);
    }

    /// Audio tracks are sound, not notes: left out of the file, and said
    /// so in a line of the card. A sampler is written with no program,
    /// since no General MIDI number names what is on its pads.
    #[test]
    fn audio_tracks_are_left_out_and_a_sampler_names_no_program() {
        let mut audio = TrackState::new("vox", 0, false, TrackKind::Audio, vec![Clip::of_notes(0, BAR, vec![note(60, 0, 100)])]);
        audio.instrument_type = None;
        let pads = track("pads", InstrumentType::Sampler, vec![Clip::of_notes(0, BAR, vec![note(60, 0, 100)])]);
        let mut tracks = vec![audio, pads];
        tracks.extend(crate::state::initial_tracks());
        let (bytes, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "t");
        assert_eq!((summary.tracks, summary.audio_tracks), (1, 1));
        let file = read::read(&bytes).unwrap();
        assert_eq!((file.parts[0].name.as_deref(), file.parts[0].program), (Some("pads"), None));

        // A solo on the vocal is a solo: the render plays only the vocal,
        // so the file holds no instrument at all.
        tracks[0].soloed = true;
        let (_, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "t");
        assert_eq!((summary.tracks, summary.audio_tracks), (0, 1));
    }

    /// What you hear: a muted track is not written, and with a solo on
    /// only the soloed one is.
    #[test]
    fn mute_and_solo_are_honoured() {
        let clip = || Clip::of_notes(0, BAR, vec![note(60, 0, 100)]);
        let mut tracks = vec![track("a", InstrumentType::Synth, vec![clip()]), track("b", InstrumentType::Synth, vec![clip()]), track("c", InstrumentType::Synth, vec![clip()])];
        tracks.extend(crate::state::initial_tracks());
        tracks[0].muted = true;
        let names = |tracks: &[TrackState]| {
            let (bytes, _) = song_to_midi(tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "t");
            read::read(&bytes).unwrap().parts.iter().map(|p| p.name.clone().unwrap()).collect::<Vec<_>>()
        };
        assert_eq!(names(&tracks), vec!["b", "c"]);
        tracks[2].soloed = true;
        assert_eq!(names(&tracks), vec!["c"]);
    }

    /// Groups by the engine's rule: a soloed group keeps its tracks, a
    /// muted one silences them, a track soloed inside a group keeps it.
    #[test]
    fn group_mute_and_solo_are_honoured() {
        let clip = || Clip::of_notes(0, BAR, vec![note(60, 0, 100)]);
        let mut group = TrackState::new("g", 0, false, TrackKind::Group, Vec::new());
        group.mixer_id = Some(9);
        let mut tracks = vec![group, track("a", InstrumentType::Synth, vec![clip()]), track("b", InstrumentType::Synth, vec![clip()]), track("c", InstrumentType::Synth, vec![clip()])];
        tracks[1].group = Some(9);
        tracks[2].group = Some(9);
        tracks.extend(crate::state::initial_tracks());
        let names = |tracks: &[TrackState]| {
            let (bytes, _) = song_to_midi(tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(BAR), "t");
            read::read(&bytes).unwrap().parts.iter().map(|p| p.name.clone().unwrap()).collect::<Vec<_>>()
        };
        tracks[0].soloed = true;
        assert_eq!(names(&tracks), vec!["a", "b"], "a soloed group's tracks were left out");
        tracks[0].soloed = false;
        tracks[0].muted = true;
        assert_eq!(names(&tracks), vec!["c"], "a muted group's tracks were written");
        tracks[0].muted = false;
        tracks[1].soloed = true;
        assert_eq!(names(&tracks), vec!["a"]);
    }

    /// A running sequencer is written from the top of the song, repeated,
    /// on the drum channel when it drives a Drum Rack; a stopped one is
    /// counted on the card.
    #[test]
    fn patterns_are_written_when_they_play_and_counted_when_they_do_not() {
        use crate::sequencer::ops::{dispatch, SeqOp};
        let mut seq = crate::sequencer::tests::drum_track();
        for step in [0u8, 8] {
            dispatch(&mut seq, SeqOp::SelectStep(step));
            dispatch(&mut seq, SeqOp::ToggleStep);
        }
        dispatch(&mut seq, SeqOp::SetPlaying(false));
        let mut tracks = vec![seq];
        tracks.extend(crate::state::initial_tracks());
        let (bytes, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(2 * BAR), "t");
        assert_eq!(summary.stopped_patterns, 1);
        assert_eq!(summary.tracks, 0);
        assert!(read::read(&bytes).unwrap().parts.is_empty());

        dispatch(&mut tracks[0], SeqOp::SetPlaying(true));
        assert!(tracks[0].sequencer.as_ref().unwrap().is_playing());
        let (bytes, summary) = song_to_midi(&tracks, &TempoMap::default(), &ChordMap::EMPTY, whole(2 * BAR), "t");
        assert_eq!(summary.stopped_patterns, 0);
        let file = read::read(&bytes).unwrap();
        assert_eq!(file.parts[0].channel, DRUM_CHANNEL);
        let starts: Vec<i64> = notes_of(&bytes)[0].iter().map(|n| n.0).collect();
        assert_eq!(starts, vec![0, BAR / 2, BAR, BAR + BAR / 2], "two bars of a one-bar pattern");
    }

    #[test]
    fn channels_skip_the_drums_and_go_round() {
        let channels: Vec<u8> = (0..17).map(melodic_channel).collect();
        assert_eq!(channels, vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 0, 1]);
    }

    /// A ramp is a staircase, a step a quarter, and the file's clock agrees
    /// with the song's at every beat.
    #[test]
    fn a_ramp_is_written_as_a_staircase_that_keeps_time() {
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 6_000, ramp: true }, TempoPoint { tick: BAR, centibpm: 18_000, ramp: false }],
            vec![MeterPoint { tick: 0, sig: Signature::COMMON }],
        );
        let steps = tempo_steps(&map);
        assert_eq!(steps.iter().map(|s| s.0).collect::<Vec<_>>(), vec![0, PPQ, 2 * PPQ, 3 * PPQ, BAR]);
        let mut seconds = 0.0;
        for (i, &(tick, micros)) in steps.iter().enumerate().take(4) {
            assert!((seconds - map.seconds_at(tick)).abs() < 1e-5, "beat {i}");
            seconds += f64::from(micros) / 1e6;
        }
        assert!((seconds - map.seconds_at(BAR)).abs() < 1e-5);
        assert_eq!(steps[4].1, 333_333, "180 bpm after the ramp");
    }

    #[test]
    fn the_card_says_what_was_written_and_what_was_not() {
        let summary = MidiSummary { tracks: 3, notes: 1204, stopped_patterns: 1, midi_fx_tracks: 2, shared_channels: true, audio_tracks: 2, ..MidiSummary::default() };
        let lines = summary.lines("2:05".into());
        assert_eq!(
            lines,
            vec![
                "2:05 \u{00b7} 3 tracks \u{00b7} 1,204 notes".to_string(),
                "1 stopped pattern left out \u{00b7} start it first".to_string(),
                "2 tracks' MIDI effects not printed \u{00b7} c prints them".to_string(),
                "2 audio tracks left out \u{00b7} a .mid holds notes only".to_string(),
                "more than 15 tracks \u{00b7} some share a MIDI channel".to_string(),
            ]
        );
        let worst = MidiSummary { stopped_patterns: 12, midi_fx_tracks: 12, audio_tracks: 12, chance: true, ..summary };
        assert!(worst.lines("12:05".into()).iter().all(|l| l.chars().count() <= 52), "a line overflows the smallest card");
    }
}
