//! The MIDI rack and the chord follow rendered offline: one road under
//! the piano roll's ghost notes, the commit that prints them into a clip,
//! and the sampler's resampler, so what the ghosts show is exactly what a
//! print writes and what playback plays.

use phosphor_core::chord_map::ChordMap;
use phosphor_core::clip::ClipEvent;
use phosphor_core::midi_fx::{Follow, Follower};

use super::MidiFxInstance;

impl crate::state::NavState {
    /// The follow a print, the ghost notes and a wingman's lit keys apply
    /// on `track`: its own mode, when there are chords to follow.
    #[must_use]
    pub fn print_follow(&self, track: &crate::state::TrackState) -> Follow {
        if self.chord_map.nothing_to_follow() {
            Follow::Off
        } else {
            track.engine_follow()
        }
    }

    /// `clip` of `tracks[track_idx]` as it plays: through the track's
    /// chord follow and MIDI rack when either is live, else its own notes,
    /// a looped clip's repeats laid out — clip-relative, whole span.
    #[must_use]
    pub fn played_notes(&self, track_idx: usize, clip: &crate::state::Clip, sample_rate: f32) -> Vec<phosphor_core::clip::NoteSnapshot> {
        let Some(track) = self.tracks.get(track_idx) else { return Vec::new() };
        self.played_notes_through(track_idx, clip, sample_rate, &track.midi_fx)
    }

    /// [`Self::played_notes`] through `rack` in place of the track's own —
    /// the track's with a device left out, say.
    #[must_use]
    pub fn played_notes_through(
        &self,
        track_idx: usize,
        clip: &crate::state::Clip,
        sample_rate: f32,
        rack: &[MidiFxInstance],
    ) -> Vec<phosphor_core::clip::NoteSnapshot> {
        let Some(track) = self.tracks.get(track_idx) else { return Vec::new() };
        let follow = self.print_follow(track);
        if !rack.iter().any(MidiFxInstance::is_active) && follow == Follow::Off {
            let mut notes: Vec<_> = clip.tiled_notes().collect();
            clip.swing(&mut notes, &self.tempo);
            return notes;
        }
        let events = render_clip_through_rack(
            clip,
            rack,
            (follow, &self.chord_map),
            (clip.start_tick, track.seat(track_idx)),
            sample_rate,
            &self.tempo,
        );
        rendered_events_to_notes(events, clip.length_ticks.max(1))
    }
}

/// Fresh effect instances from the front end's mirror, ready to run
/// offline.
///
/// The one place a rack is built from what the panel holds: the ghost
/// render below and the sampler's resampler
/// ([`crate::sampler::render`]) both call it, so a device that gains a
/// setting cannot end up applied in one render and not the other.
/// Bypassed slots are left out — bypassed is absent, everywhere.
#[must_use]
pub fn build_offline_rack(
    rack: &[MidiFxInstance],
    sample_rate: f32,
    max_block: usize,
) -> Vec<Box<dyn phosphor_core::midi_fx::MidiEffect>> {
    let mut chain: Vec<Box<dyn phosphor_core::midi_fx::MidiEffect>> = Vec::new();
    for slot in rack.iter().filter(|s| !s.bypass) {
        let Some(mut fx) = phosphor_core::midi_fx::build_midi_fx(slot.fx_type.key()) else {
            continue;
        };
        for (index, &value) in slot.params.iter().enumerate() {
            fx.set_parameter(index, value);
        }
        if !slot.custom_chords.is_empty() {
            fx.set_progression(&slot.custom_chords);
        }
        fx.init(f64::from(sample_rate), max_block);
        fx.reset();
        chain.push(fx);
    }
    chain
}

/// A clip's events bent onto the chord track by the same follow stage the
/// audio thread runs, worked in ticks so nothing moves in time. `events`
/// are clip-relative and sorted; `clip_start_tick` places them in the song,
/// which picks each note's chord. Notes struck on one tick are one group,
/// as notes struck on one sample are on the audio thread.
#[must_use]
pub fn follow_clip_events(events: &[ClipEvent], mode: Follow, chords: &ChordMap, clip_start_tick: i64) -> Vec<ClipEvent> {
    if mode == Follow::Off || chords.nothing_to_follow() {
        return events.to_vec();
    }
    // The whole clip through the stage at once, each event's "sample" its
    // index, so a chord struck a hair apart is voiced as one group here
    // exactly as it is on the audio thread.
    let feed: Vec<phosphor_plugin::MidiEvent> = events
        .iter()
        .enumerate()
        .map(|(i, e)| phosphor_plugin::MidiEvent { sample_offset: i as u32, status: e.status, data1: e.data1, data2: e.data2 })
        .collect();
    let tick_of = |offset: u32| events.get(offset as usize).map_or(0, |e| e.tick);
    // A retriggered key can owe an off before its on, and a flush one off
    // a pitch: room for every case.
    let mut bent = Vec::with_capacity(feed.len() * 2 + 128);
    let mut follower = Follower::new();
    follower.process(mode, chords, &feed, |offset| clip_start_tick + tick_of(offset), &mut bent);
    let mut out: Vec<ClipEvent> =
        bent.iter().map(|e| ClipEvent::new(tick_of(e.sample_offset), e.status, e.data1, e.data2)).collect();
    // A note the clip leaves open closes at its last event.
    bent.clear();
    follower.flush(&mut bent);
    let last = events.last().map_or(0, |e| e.tick);
    out.extend(bent.iter().map(|e| ClipEvent::new(last, e.status, e.data1, e.data2)));
    out
}

/// Render a clip through its track's chord follow and MIDI rack, offline —
/// the one code path under both the piano roll's ghost notes and the
/// commit action, so what the ghosts show is exactly what a commit would
/// print.
///
/// Fresh effect instances are built from the mirror and run from reset
/// state in fixed blocks, which is what makes the render deterministic:
/// the same clip through the same settings always produces the same notes.
/// Only notes and each key's pressure come back, clip-relative and clamped
/// to the clip — the pressure rides on the notes the chain made, so a
/// fitted or chorded note keeps it; the other controllers pass through the
/// chain unchanged and the clip already owns them.
///
/// Notes left to chance are thrown first, as the engine throws them the
/// first time through for the track at `seat` — before the rack, as on the
/// audio thread — so a print holds one pass, every note of it sure.
#[must_use]
pub fn render_clip_through_rack(
    clip: &crate::state::Clip,
    rack: &[MidiFxInstance],
    (follow, chords): (Follow, &ChordMap),
    (clip_start_tick, seat): (i64, u32),
    sample_rate: f32,
    map: &phosphor_core::tempo_map::TempoMap,
) -> Vec<ClipEvent> {
    use phosphor_core::midi_fx::MidiFxContext;

    let tempo_bpm = map.bpm_at(clip_start_tick);
    let mut chain = build_offline_rack(rack, sample_rate, 256);
    // Repeats and all: each time round a looped clip throws its own dice.
    let mut thrown = clip.clone();
    thrown.unroll();
    phosphor_core::chance::first_pass(&mut thrown.notes, seat, clip_start_tick);
    let mut input = thrown.events_for_audio(map);
    input.sort_by_key(|e| (e.tick, phosphor_core::clip::same_tick_order(e.status)));
    let input = follow_clip_events(&input, follow, chords, clip_start_tick);
    if chain.is_empty() {
        return input.into_iter().filter(|e| matches!(e.status & 0xF0, 0x90 | 0x80 | 0xA0)).collect();
    }

    const BLOCK: u32 = 256;
    let ticks_per_sample = (tempo_bpm * phosphor_core::transport::Transport::PPQ as f64)
        / (60.0 * f64::from(sample_rate));
    let block_ticks = f64::from(BLOCK) * ticks_per_sample;
    let length = clip.length_ticks.max(1);
    // A beat of tail lets gates that reach past the end close on their own.
    let total_ticks = length as f64 + phosphor_core::transport::Transport::PPQ as f64;
    let blocks = (total_ticks / block_ticks).ceil() as i64;

    let mut events = Vec::new();
    let mut feed: Vec<phosphor_plugin::MidiEvent> = Vec::new();
    let mut buf_a: Vec<phosphor_plugin::MidiEvent> = Vec::with_capacity(1024);
    let mut buf_b: Vec<phosphor_plugin::MidiEvent> = Vec::with_capacity(1024);
    let mut cursor = 0usize; // next input event to feed
    let sorted = input;

    for b in 0..blocks {
        let start_rel = (b as f64 * block_ticks) as i64;
        let end_rel = ((b + 1) as f64 * block_ticks) as i64;
        feed.clear();
        while cursor < sorted.len() && sorted[cursor].tick < end_rel {
            let e = &sorted[cursor];
            let offset = ((e.tick - start_rel).max(0) as f64 / ticks_per_sample) as u32;
            feed.push(phosphor_plugin::MidiEvent {
                sample_offset: offset.min(BLOCK - 1),
                status: e.status,
                data1: e.data1,
                data2: e.data2,
            });
            cursor += 1;
        }
        let ctx = MidiFxContext {
            sample_rate,
            tempo_bpm,
            playing: true,
            num_frames: BLOCK,
            block_start_tick: clip_start_tick + start_rel,
            ticks_per_sample,
            chords,
            first_tick: clip_start_tick + start_rel,
            // The clip begins with the first block, as it does in playback.
            clip_start: (b == 0).then_some(0),
        };
        buf_a.clear();
        buf_a.extend_from_slice(&feed);
        for fx in &mut chain {
            buf_b.clear();
            fx.process(&buf_a, &mut buf_b, &ctx);
            std::mem::swap(&mut buf_a, &mut buf_b);
        }
        for e in &buf_a {
            if !matches!(e.status & 0xF0, 0x90 | 0x80 | 0xA0) {
                continue;
            }
            let tick = start_rel + (f64::from(e.sample_offset) * ticks_per_sample) as i64;
            events.push(ClipEvent::new(tick.min(length), e.status, e.data1, e.data2));
        }
    }
    // Anything still latched or gated closes at the end.
    buf_a.clear();
    for fx in &mut chain {
        fx.flush(&mut buf_a);
    }
    for e in &buf_a {
        if e.status & 0xF0 == 0x80 {
            events.push(ClipEvent::new(length, e.status, e.data1, e.data2));
        }
    }
    events
}

/// Pair a rendered event stream into displayable notes — the same pairing
/// the recorder's snapshot uses, borrowed through [`MidiClip`].
#[must_use]
pub fn rendered_events_to_notes(
    events: Vec<phosphor_core::clip::ClipEvent>,
    length_ticks: i64,
) -> Vec<phosphor_core::clip::NoteSnapshot> {
    let clip = phosphor_core::clip::MidiClip::new(0, length_ticks, events);
    phosphor_core::clip::ClipSnapshot::from_clip(0, 0, &clip).notes
}
#[cfg(test)]
mod render_tests {
    use super::*;
    use crate::state::MidiFxType;
    use phosphor_core::clip::NoteSnapshot;
    use phosphor_core::transport::Transport;

    const BAR: i64 = Transport::PPQ * 4;
    const NO_FOLLOW: (Follow, &ChordMap) = (Follow::Off, &ChordMap::EMPTY);

    fn one_note_clip(note: u8, start_tick: i64, duration_ticks: i64) -> crate::state::Clip {
        crate::state::Clip {
            number: 1,
            width: 4,
            has_content: true,
            start_tick: 0,
            length_ticks: BAR,
            notes: vec![NoteSnapshot::new(note, 100, start_tick, duration_ticks)],
            hidden_notes: Vec::new(),
            controls: Vec::new(),
            audio: None,
            loop_ticks: None,
            link: None,
            groove: None,
            pattern: None,
        }
    }

    /// No active devices: the render is the clip's own notes, untouched.
    #[test]
    fn an_empty_rack_renders_identity() {
        let clip = one_note_clip(60, 0, 960);
        let events = render_clip_through_rack(&clip, &[], NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        let notes = rendered_events_to_notes(events, BAR);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].note, 60);
        assert_eq!(notes[0].start_tick, 0);

        // Bypassed counts as absent.
        let mut arp = MidiFxInstance::new(MidiFxType::Arp);
        arp.bypass = true;
        let events = render_clip_through_rack(&clip, &[arp], NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        assert_eq!(rendered_events_to_notes(events, BAR).len(), 1);
    }

    /// A print is one time through: notes left to chance come out as the
    /// engine's first pass plays them, for the track's seat and where the
    /// clip sits in the song, and the ones that play are printed sure.
    #[test]
    fn a_print_throws_the_first_pass() {
        let mut clip = one_note_clip(60, 0, 120);
        clip.start_tick = 2 * BAR;
        clip.notes = (0..16).map(|i| NoteSnapshot { chance: 50, ..NoteSnapshot::new(60 + i as u8, 100, i * 240, 120) }).collect();
        let rack = vec![MidiFxInstance::new(MidiFxType::Chord)];
        let mut first = clip.notes.clone();
        phosphor_core::chance::first_pass(&mut first, 4, 2 * BAR);
        // Through an empty rack the print is exactly the first pass...
        let plain = rendered_events_to_notes(render_clip_through_rack(&clip, &[], NO_FOLLOW, (2 * BAR, 4), 44_100.0, &phosphor_core::tempo_map::TempoMap::default()), BAR);
        let key = |n: &NoteSnapshot| (n.start_tick, n.note, n.chance);
        let mut plain_keys: Vec<_> = plain.iter().map(key).collect();
        plain_keys.sort_unstable();
        assert_eq!(plain_keys, first.iter().map(key).collect::<Vec<_>>());
        // ...and through a device the skipped notes never reach it. (These
        // keys sit above the chord device's split, so they pass through it
        // by pitch, placed to the block's sample.)
        let printed = rendered_events_to_notes(render_clip_through_rack(&clip, &rack, NO_FOLLOW, (2 * BAR, 4), 44_100.0, &phosphor_core::tempo_map::TempoMap::default()), BAR);
        let pitches: std::collections::BTreeSet<u8> = printed.iter().map(|n| n.note).collect();
        assert_eq!(pitches, first.iter().map(|n| n.note).collect(), "a skipped note reached the rack");
    }

    /// The chord device prints a chord for a one-key clip, and prints the
    /// same chord every time — determinism is what makes ghosts honest.
    #[test]
    fn a_chord_renders_deterministically() {
        let clip = one_note_clip(48, 0, 1920);
        let rack = vec![MidiFxInstance::new(MidiFxType::Chord)];
        let a = render_clip_through_rack(&clip, &rack, NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        let b = render_clip_through_rack(&clip, &rack, NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        assert_eq!(a, b, "two renders of the same clip differed");
        let notes = rendered_events_to_notes(a, BAR);
        assert!(notes.len() >= 4, "one key should print a full chord, got {notes:?}");
        // Every printed note starts where the key was pressed.
        assert!(notes.iter().all(|n| n.start_tick < 60), "the chord smeared: {notes:?}");
    }

    /// A held note through the arp prints a run of short notes on the
    /// grid, every one closed inside the clip.
    #[test]
    fn an_arp_prints_a_run_that_closes() {
        let clip = one_note_clip(60, 0, BAR - 60);
        let rack = vec![MidiFxInstance::new(MidiFxType::Arp)];
        let events = render_clip_through_rack(&clip, &rack, NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        let notes = rendered_events_to_notes(events, BAR);
        // A bar of 1/16ths from a held note: sixteen steps, give or take
        // the boundary.
        assert!(
            (14..=17).contains(&notes.len()),
            "expected about sixteen steps, got {}: {notes:?}",
            notes.len()
        );
        assert!(notes.iter().all(|n| n.note == 60));
        assert!(
            notes.iter().all(|n| n.start_tick + n.duration_ticks <= BAR),
            "a step ran past the clip"
        );
        // The steps land on the 1/16 grid.
        for n in &notes {
            let miss = n.start_tick.rem_euclid(240).min(240 - n.start_tick.rem_euclid(240));
            assert!(miss <= 12, "a step missed the grid by {miss}: {notes:?}");
        }
    }

    /// Chord into arp, printed: the run walks the chord's tones.
    #[test]
    fn the_full_chain_prints_the_rolling_voicing() {
        let clip = one_note_clip(48, 0, BAR - 60);
        let mut chord = MidiFxInstance::new(MidiFxType::Chord);
        chord.params[5] = 0.0; // bass off, for clean pitch-class checks
        let rack = vec![chord, MidiFxInstance::new(MidiFxType::Arp)];
        let events = render_clip_through_rack(&clip, &rack, NO_FOLLOW, (0, 0), 44_100.0, &phosphor_core::tempo_map::TempoMap::default());
        let notes = rendered_events_to_notes(events, BAR);
        let mut pc: Vec<u8> = notes.iter().map(|n| n.note % 12).collect();
        pc.sort_unstable();
        pc.dedup();
        assert_eq!(pc, vec![0, 4, 7, 11], "the printed run is not the chord: {pc:?}");
        assert!(notes.len() > 8, "the chain printed too few steps: {}", notes.len());
    }
}
