//! A clip's groove (`;` in the roll): the swing and push it plays with.
//!
//! Played, never written. The notes stay on the grid they were drawn on,
//! and the one road every note takes to be heard —
//! [`Clip::events_for_audio`], under playback, renders, freezes, prints
//! and MIDI export alike — plays them swung, so what is exported is what
//! was heard. The swing counts from the song's first tick — its pairs are
//! the song's sixteenths or eighths, wherever the clip sits — so a clip
//! cut in two, moved, or merged swings on as it did; it is applied to one
//! time round before a loop is tiled, so every repeat swings alike. The
//! push moves the whole clip ahead of the beat or behind it.
//!
//! Recording into a grooved clip keeps each note where it was heard: the
//! take is taken back through the groove ([`unswing`]) before it
//! lands, so playing it back plays what was played. `c` in the card
//! writes the groove into the notes and turns it off.

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::groove::Groove;
use phosphor_core::tempo_map::TempoMap;

use super::Clip;

/// The grids a swing goes on, as a word and ticks: the MPC's sixteenth
/// first, then the eighth.
pub const SWING_GRIDS: [(&str, i64); 2] = [("1/16", 240), ("1/8", 480)];

/// How far the push goes either way, in milliseconds.
pub const MAX_PUSH_MS: i16 = 30;

/// Ticks in `ms` milliseconds at `bpm`.
#[must_use]
pub fn ms_to_ticks(ms: f64, bpm: f64) -> i64 {
    (ms * bpm * phosphor_core::transport::Transport::PPQ as f64 / 60_000.0).round() as i64
}

/// The words a groove is shown by, in the roll's header: `swing 62 1/16
/// +8ms`, or `sw62` with no room. Nothing for a groove that moves nothing.
#[must_use]
pub fn groove_words(g: &Groove, narrow: bool) -> Option<String> {
    if g.is_off() {
        return None;
    }
    let grid = SWING_GRIDS.iter().find(|(_, t)| *t == g.step).map_or("1/16", |(w, _)| w);
    let ms = g.push_ms;
    let push = if ms == 0 { String::new() } else { format!(" {ms:+}ms") };
    Some(match (narrow, g.swing > phosphor_core::groove::MIN_SWING) {
        (true, true) => format!("sw{}", g.swing),
        (true, false) => format!("{ms:+}ms"),
        (false, true) => format!("swing {} {grid}{push}", g.swing),
        (false, false) => format!("push{push}"),
    })
}

impl Clip {
    /// The groove the clip plays with, when it moves anything.
    #[must_use]
    pub fn playing_groove(&self) -> Option<Groove> {
        self.groove.filter(|g| !g.is_off())
    }

    /// `notes` — the clip's, as it lays them over its span — moved to
    /// where its groove plays them, starts and ends alike. An early push
    /// may take a note before the clip's first tick: the engine plays a
    /// clip's notes by song tick, so the first beat leads with the rest —
    /// though never before the song's first tick, where nothing can play.
    /// An end stays inside the span, where every note's end is kept.
    pub fn swing(&self, notes: &mut [NoteSnapshot], map: &TempoMap) {
        let Some(g) = self.playing_groove() else { return };
        let (at, len) = (self.start_tick, self.length_ticks.max(1));
        for n in notes {
            let start = (g.play(at + n.start_tick, map) - at).clamp(-at, len - 1);
            let end = (g.play(at + n.end_tick(), map) - at).clamp(start + 1, len.max(start + 1));
            n.start_tick = start;
            n.duration_ticks = end - start;
        }
    }

    /// The clip's own notes where it plays them, kept on its content —
    /// none before its first tick — or `None` when it plays them as drawn:
    /// what a print or a merge writes in.
    #[must_use]
    pub fn grooved_notes(&self, map: &TempoMap) -> Option<Vec<NoteSnapshot>> {
        self.playing_groove()?;
        let len = self.content_ticks().max(1);
        let mut notes = self.notes.clone();
        self.swing(&mut notes, map);
        for n in &mut notes {
            let end = n.end_tick().min(len);
            n.start_tick = n.start_tick.clamp(0, len - 1);
            n.duration_ticks = (end - n.start_tick).max(1);
        }
        Some(notes)
    }

    /// The notes where they are heard: swung by the groove, or as drawn.
    /// What a merge of clips with different grooves (or none) keeps, so
    /// the one clip it makes plays straight and sounds as they did.
    #[must_use]
    pub fn heard_notes(&self, map: &TempoMap) -> std::borrow::Cow<'_, [NoteSnapshot]> {
        match self.grooved_notes(map) {
            Some(swung) => std::borrow::Cow::Owned(swung),
            None => std::borrow::Cow::Borrowed(&self.notes),
        }
    }

    /// The groove written into the notes, and turned off: they now sit
    /// where they were heard. Returns how many moved.
    pub fn print_groove(&mut self, map: &TempoMap) -> usize {
        let Some(swung) = self.grooved_notes(map) else { return 0 };
        let moved = swung.iter().zip(&self.notes).filter(|(a, b)| a.start_tick != b.start_tick).count();
        self.notes = swung;
        self.groove = None;
        moved
    }
}

/// Notes heard at their ticks from `origin` in the song, taken back
/// through the groove `g`: what a take recorded against a grooved clip is
/// kept as, so the clip plays it back where it was played.
pub fn unswing(g: &Groove, notes: &mut [NoteSnapshot], origin: i64, map: &TempoMap) {
    for n in notes {
        let start = (g.unplay(origin + n.start_tick, map) - origin).max(0);
        let end = (g.unplay(origin + n.end_tick(), map) - origin).max(start + 1);
        n.start_tick = start;
        n.duration_ticks = end - start;
    }
}

impl super::NavState {
    /// The groove a take onto `track_idx` lands in: the one every clip it
    /// merges with plays — the take is then kept as it was heard against
    /// them. Clips that play differently, or none, merge straight, each
    /// written in as it was heard; so does a take onto an empty stretch.
    #[must_use]
    pub fn take_groove(&self, track_idx: usize, snap: &phosphor_core::clip::ClipSnapshot) -> Option<Groove> {
        let mut touched = self.tracks.get(track_idx)?.clips.iter().filter(|c| take_touches(c, snap)).map(Clip::playing_groove);
        let first = touched.next()??;
        touched.all(|g| g == Some(first)).then_some(first)
    }
}

/// Whether a take lands on clip `c`: it overlaps it, or starts within a
/// beat of it, so a take and its own clip from the pass before cannot
/// drift apart over a rounding gap. The one rule a take's merge obeys.
#[must_use]
pub fn take_touches(c: &Clip, snap: &phosphor_core::clip::ClipSnapshot) -> bool {
    let (start, end) = (snap.start_tick, snap.start_tick + snap.length_ticks);
    let c_end = c.start_tick + c.length_ticks;
    let overlaps = c.start_tick < end && start < c_end;
    overlaps || (c.start_tick - start).abs() <= phosphor_core::transport::Transport::PPQ
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR: i64 = 3840;

    fn hats() -> Clip {
        Clip::of_notes(0, BAR, (0..16).map(|k| NoteSnapshot::new(42, 100, k * 240, 120)).collect())
    }

    fn map() -> TempoMap {
        TempoMap::default()
    }

    fn ons(e: &[phosphor_core::clip::ClipEvent]) -> Vec<i64> {
        e.iter().filter(|e| e.status & 0xF0 == 0x90).map(|e| e.tick).collect()
    }

    #[test]
    fn a_swung_clip_plays_its_offbeats_late_and_its_notes_stay_put() {
        let mut clip = hats();
        let straight = clip.events_for_audio(&map());
        clip.groove = Some(Groove { swing: 75, ..Groove::straight(240) });
        let swung = clip.events_for_audio(&map());
        assert_eq!(ons(&straight)[..4], [0, 240, 480, 720]);
        assert_eq!(ons(&swung)[..4], [0, 360, 480, 840]);
        assert_eq!(clip.notes[1].start_tick, 240, "the drawn note did not move");
    }

    #[test]
    fn a_looped_clip_swings_every_time_round_alike() {
        let mut clip = Clip::of_notes(0, 2 * BAR, vec![NoteSnapshot::new(42, 100, 240, 100)]);
        clip.loop_ticks = Some(BAR);
        clip.groove = Some(Groove { swing: 62, ..Groove::straight(240) });
        assert_eq!(ons(&clip.events_for_audio(&map())), vec![297, BAR + 297]);
    }

    #[test]
    fn a_7_8_bar_leaves_the_eighths_after_it_swinging_as_before() {
        use phosphor_core::tempo_map::{MeterPoint, Signature, TempoPoint};
        // 4/4, bar 5 in 7/8, 4/4 again from bar 6.
        let bar6 = 4 * BAR + 7 * 480;
        let map = TempoMap::new(
            vec![TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
            vec![
                MeterPoint { tick: 0, sig: Signature::COMMON },
                MeterPoint { tick: 4 * BAR, sig: Signature::new(7, 8).unwrap() },
                MeterPoint { tick: bar6, sig: Signature::COMMON },
            ],
        );
        let eighths = |at: i64| Clip::of_notes(at, BAR, (0..8).map(|k| NoteSnapshot::new(42, 100, k * 480, 100)).collect());
        let mut first = eighths(0);
        let mut sixth = eighths(bar6);
        for clip in [&mut first, &mut sixth] {
            clip.groove = Some(Groove { swing: 66, ..Groove::straight(480) });
        }
        // Bar 6 swings exactly as bar 1: its downbeats on time, its
        // off-eighths late by the same.
        assert_eq!(ons(&sixth.events_for_audio(&map)), ons(&first.events_for_audio(&map)));
        assert_eq!(ons(&sixth.events_for_audio(&map))[..2], [0, 480 + 153]);
    }

    #[test]
    fn an_early_push_takes_the_first_beat_early_too_every_time_round() {
        let mut clip = Clip::of_notes(BAR, 2 * BAR, vec![NoteSnapshot::new(36, 100, 0, 240), NoteSnapshot::new(38, 100, 960, 240)]);
        clip.loop_ticks = Some(BAR);
        clip.groove = Some(Groove { push_ms: -10, ..Groove::straight(240) });
        // 10 ms at 120 bpm is 19 ticks: the downbeat leads like the rest,
        // before the clip's first tick the first time round.
        assert_eq!(ons(&clip.events_for_audio(&map())), vec![-19, 941, BAR - 19, BAR + 941]);
        // At the song's very start there is nothing earlier to play on.
        let at_zero = Clip { start_tick: 0, ..clip };
        assert_eq!(ons(&at_zero.events_for_audio(&map()))[..2], [0, 941]);
    }

    #[test]
    fn a_late_push_moves_the_last_note_and_keeps_its_end_in_the_clip() {
        let mut clip = Clip::of_notes(0, BAR, vec![NoteSnapshot::new(36, 100, 0, 240), NoteSnapshot::new(38, 100, BAR - 480, 480)]);
        clip.groove = Some(Groove { push_ms: 10, ..Groove::straight(240) });
        let events = clip.events_for_audio(&map());
        assert_eq!(ons(&events), vec![19, BAR - 480 + 19]);
        let last_off = events.iter().filter(|e| e.status & 0xF0 == 0x80).map(|e| e.tick).max().unwrap();
        assert_eq!(last_off, BAR - 1, "the last note's end left the clip, where a loop's wrap would never end it");
    }

    #[test]
    fn a_clip_cut_in_two_or_moved_by_a_bar_swings_on_the_songs_grid() {
        let mut clip = hats();
        clip.groove = Some(Groove { swing: 66, ..Groove::straight(240) });
        let song = |c: &Clip| ons(&c.events_for_audio(&map())).into_iter().map(|t| c.start_tick + t).collect::<Vec<_>>();
        let whole = song(&clip);
        // Cut on an odd sixteenth: the right half starts on a pushed line.
        let (left, right) = clip.cut_at(720, &phosphor_core::tempo_map::TempoMap::default()).unwrap();
        let mut halves = song(&left);
        halves.extend(song(&right));
        assert_eq!(halves, whole, "the halves do not swing as the whole did");
        let moved = Clip { start_tick: BAR, ..clip.clone() };
        assert_eq!(song(&moved), whole.iter().map(|t| t + BAR).collect::<Vec<_>>());
    }

    #[test]
    fn printing_the_groove_plays_the_same_and_turns_it_off() {
        let mut clip = hats();
        clip.groove = Some(Groove { swing: 66, push_ms: 6, ..Groove::straight(240) });
        let heard = clip.events_for_audio(&map());
        assert_eq!(clip.print_groove(&map()), 16);
        assert_eq!(clip.groove, None);
        assert_eq!(clip.events_for_audio(&map()), heard, "the print sounds as the groove did");
    }

    #[test]
    fn a_take_against_the_groove_plays_back_where_it_was_played() {
        let mut clip = hats();
        clip.groove = Some(Groove { swing: 62, ..Groove::straight(480) });
        let mut take = vec![NoteSnapshot::new(60, 100, 535, 200), NoteSnapshot::new(62, 100, 1000, 300)];
        let heard = take.clone();
        unswing(&clip.groove.unwrap(), &mut take, clip.start_tick, &map());
        clip.notes = take;
        let played = clip.grooved_notes(&map()).unwrap();
        for (p, h) in played.iter().zip(&heard) {
            assert!((p.start_tick - h.start_tick).abs() <= 1, "{} came back as {}", h.start_tick, p.start_tick);
            assert!((p.end_tick() - h.end_tick()).abs() <= 1);
        }
    }

    #[test]
    fn a_push_saves_in_milliseconds_and_an_old_tick_push_still_reads() {
        let g = Groove { swing: 58, push_ms: -12, ..Groove::straight(480) };
        let saved = serde_json::to_string(&crate::session::SessionGroove::of(&g).unwrap()).unwrap();
        assert!(saved.contains("\"push_ms\":-12") && !saved.contains("shift"), "{saved}");
        let back: crate::session::SessionGroove = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.to_groove(), Some(g));
        // 19 ticks, as the first build wrote it, read at 120 bpm: 10 ms.
        let old: crate::session::SessionGroove = serde_json::from_str(r#"{"swing":58,"step":480,"shift":19}"#).unwrap();
        assert_eq!(old.to_groove().map(|g| g.push_ms), Some(10));
    }

    #[test]
    fn the_words_say_what_is_on() {
        let g = Groove { swing: 62, push_ms: 8, ..Groove::straight(240) };
        assert_eq!(groove_words(&g, false).as_deref(), Some("swing 62 1/16 +8ms"));
        assert_eq!(groove_words(&g, true).as_deref(), Some("sw62"));
        assert_eq!(groove_words(&Groove::straight(240), false), None);
        let push = Groove { push_ms: -10, ..Groove::straight(480) };
        assert_eq!(groove_words(&push, false).as_deref(), Some("push -10ms"));
    }
}
