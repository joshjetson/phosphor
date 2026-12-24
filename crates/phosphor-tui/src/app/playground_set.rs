//! App methods: the playground's set — chains of circles and their links,
//! a link rehearsed on the cue, a circle's downbeat set by ear, a deck
//! nudged, and the set recorded. Each action is one function a key and a
//! click both call; the rules are `phosphor_app::playground`'s.
//!
//! A link's transition (`t`) and a downbeat (`g`) are edits of many
//! presses held open on one circle: each press is heard at once, Enter
//! keeps them as one undo step, Esc puts the circle back as it was.

use super::*;
use crate::state::undo::{StateSlice, UndoScope};
use phosphor_app::playground::chain::Part;
use phosphor_app::playground::decks::{clock_words, Deck};
use phosphor_app::playground::screen::{Held, Holding};
use phosphor_app::playground::{downbeat, SlotSource, Song};

/// The small nudge of a deck, in milliseconds, and the big one as a share
/// of a beat.
const NUDGE_MS: f64 = 10.0;
const NUDGE_BEAT: f64 = 1.0 / 16.0;

impl App {
    // ── Links ──

    /// `L`: link circle `index` to the next one picked — the cursor walks
    /// to it and Enter, or a click, links.
    pub(crate) fn start_link(&mut self, index: usize) {
        self.nav.playground_screen.linking = Some(index);
        let name = self.circle_name(index);
        self.flash(format!("pick where {name} goes \u{b7} enter links"));
    }

    /// Enter on the circle picked, or a click on it: the link made, one
    /// undo step.
    pub(crate) fn finish_link(&mut self, to: usize) {
        let Some(from) = self.nav.playground_screen.linking.take() else { return };
        self.link_circles(from, to);
    }

    /// Circle `from` linked into circle `to`, one undo step: what `L` and
    /// a wire drawn from a port both end in.
    pub(crate) fn link_circles(&mut self, from: usize, to: usize) {
        let (name, into) = (self.circle_name(from), self.circle_name(to));
        if from != to && self.nav.playground.linked_to(from) == Some(to) {
            return self.flash(format!("{name} goes to {into} already \u{b7} t sets how"));
        }
        match self.edit_playground("link", |pg, _, _| pg.link(from, to)) {
            Ok(Some(was)) => {
                let was = self.nav.playground.index_of(was).map_or_else(String::new, |i| self.circle_name(i));
                self.flash(format!("{name} now goes to {into} (was {was}) \u{b7} its transition kept"));
            }
            Ok(None) => self.flash(format!("{name} goes to {into} \u{b7} t sets how")),
            Err(why) => self.flash(why),
        }
    }

    /// `t`: circle `index`'s link held open for its transition.
    pub(crate) fn hold_link(&mut self, index: usize) {
        if self.nav.playground.slots.get(index).and_then(|s| s.link).is_none() {
            let name = self.circle_name(index);
            return self.flash(format!("{name} leads nowhere \u{b7} L links it"));
        }
        self.hold(index, Holding::Link);
    }

    /// Hold `what` of circle `index` open: the app's one held edit, so
    /// undo, redo and anything else that drops it keep it first.
    pub(super) fn hold(&mut self, index: usize, what: Holding) {
        self.drop_held_edit();
        let label = match what {
            Holding::Link => "link transition",
            Holding::Downbeat { .. } => "downbeat",
            Holding::Move => "move circle",
        };
        self.held_edit = Some((self.nav.undo_checkpoint(UndoScope::Playground), label));
        self.nav.playground_screen.held = Some(Held { index, what });
    }

    /// A part of the held link moved `steps`: heard on the next time it
    /// comes round, a rehearsal's included.
    pub(crate) fn step_held_link(&mut self, part: Part, steps: i32) {
        let Some(index) = self.held_index(|h| h.what == Holding::Link) else { return };
        if let Some(link) = self.play_playground(|pg, _, _| pg.step_link(index, part, steps)) {
            self.flash(format!(
                "in {} bars from the end \u{b7} mix {} bars \u{b7} {}x",
                link.start, link.mix, link.plays
            ));
        }
    }

    /// The circle held, when what it holds is `what`.
    pub(super) fn held_index(&self, what: impl Fn(&Held) -> bool) -> Option<usize> {
        self.nav.playground_screen.held.as_ref().filter(|h| what(h)).map(|h| h.index)
    }

    /// The edit held open settled: kept as one undo step, or — `keep`
    /// false — the circles put back as they were.
    pub(crate) fn settle_held(&mut self, keep: bool) {
        if self.nav.playground_screen.held.is_none() {
            return;
        }
        if keep {
            self.drop_held_edit();
            return;
        }
        self.nav.playground_screen.held = None;
        if let Some((StateSlice::Playground { circles }, _)) = self.held_edit.take() {
            self.apply_playground_slice(&circles);
        }
    }

    /// `d` on a held link: ask before it goes.
    pub(crate) fn ask_unlink(&mut self) {
        let Some(index) = self.held_index(|h| h.what == Holding::Link) else { return };
        let (name, into) = (self.circle_name(index), self.nav.playground.linked_to(index).map(|i| self.circle_name(i)));
        self.ask_about(index);
        let words = format!("Unlink {name} \u{2192} {}?  y/n", into.unwrap_or_default());
        self.nav.confirm_modal.show(ConfirmKind::Unlink, &words);
    }

    /// Yes: the link goes, one undo step after the transition's.
    pub(crate) fn unlink_circle(&mut self) {
        self.settle_held(true);
        let Some(index) = self.asked_circle() else { return };
        if self.edit_playground("unlink", |pg, _, _| pg.unlink(index)).is_some() {
            let name = self.circle_name(index);
            self.flash(format!("{name} leads nowhere now \u{b7} u brings it back"));
        }
    }

    // ── Rehearsing a link ──

    /// `E`: circle `index` into the one it leads to, in the headphones at
    /// the transition's real timing, round and round — or, on the circle
    /// being rehearsed, stopped. On another, that one's is heard instead.
    pub(crate) fn toggle_rehearsal(&mut self, index: usize) {
        let was = self.nav.playground.rehearsing();
        if self.play_playground(|pg, _, out| pg.stop_rehearsal(out)) && was == Some(index) {
            return self.flash("the rehearsal stops");
        }
        if self.cue_refused() {
            return;
        }
        match self.play_playground(|pg, song, out| pg.rehearse(index, song, out)) {
            Ok(()) => {
                let into = self.nav.playground.linked_to(index).map(|i| self.circle_name(i)).unwrap_or_default();
                let name = self.circle_name(index);
                self.flash(format!("in the cue: {name} into {into} \u{b7} t edits"));
            }
            Err(why) => self.flash(why),
        }
    }

    // ── The downbeat ──

    /// `g`: circle `index`'s downbeat held for setting by ear, the start of
    /// its recording drawn under the circles.
    pub(crate) fn hold_downbeat(&mut self, index: usize) {
        let pg = &self.nav.playground;
        let Some(slot) = pg.slots.get(index) else { return };
        let SlotSource::File { pcm: Some(pcm), .. } = &slot.source else {
            let words = if matches!(slot.source, SlotSource::Track { .. }) {
                format!("{} starts on its clip's bar already", slot.name)
            } else {
                format!("{} is not read yet \u{b7} a moment", slot.name)
            };
            return self.flash(words);
        };
        let song = Song { tracks: &self.nav.tracks, tempo: &self.nav.tempo };
        // Two bars at the circle's own tempo, and a bar past its downbeat.
        let bar = 60.0 / pg.bpm_of(index, song) * song.quarters_per_bar();
        let seconds = (2.0 * bar).max(slot.downbeat + bar);
        let peaks = downbeat::peaks(pcm, seconds, STRIP_PEAKS);
        self.hold(index, Holding::Downbeat { peaks, seconds });
        self.flash("h/l nudge \u{b7} H/L a beat \u{b7} G guesses \u{b7} enter keeps");
    }

    /// The held downbeat moved: by `seconds`, or — `None` — to the guess.
    pub(crate) fn move_downbeat(&mut self, by: Option<f64>) {
        let Some(index) = self.held_downbeat() else { return };
        let to = match by {
            Some(by) => self.nav.playground.slots[index].downbeat + by,
            None => match &self.nav.playground.slots[index].source {
                SlotSource::File { pcm: Some(pcm), .. } => downbeat::guess(pcm),
                _ => return,
            },
        };
        self.put_downbeat(to);
    }

    /// The held downbeat put at `seconds` into the recording: a click on
    /// the strip, and every key's move.
    pub(crate) fn put_downbeat(&mut self, seconds: f64) {
        let Some(index) = self.held_downbeat() else { return };
        if let Some(at) = self.play_playground(|pg, song, out| pg.set_downbeat(index, seconds, song, out)) {
            self.flash(format!("beat one at {:.3} s", at));
        }
    }

    fn held_downbeat(&self) -> Option<usize> {
        self.held_index(|h| matches!(h.what, Holding::Downbeat { .. }))
    }

    /// A beat of the held circle, in seconds: H and L's step.
    pub(crate) fn beat_seconds(&self, index: usize) -> f64 {
        let song = Song { tracks: &self.nav.tracks, tempo: &self.nav.tempo };
        60.0 / self.nav.playground.bpm_of(index, song).max(1.0)
    }

    // ── Nudging a deck ──

    /// `,` `.` `<` `>`: the deck the cursor's circle plays on — else deck
    /// B, the one coming in — pushed ahead or behind, `beats` of a beat or
    /// `ms` milliseconds.
    pub(crate) fn nudge_deck(&mut self, ahead: bool, big: bool) {
        let pg = &self.nav.playground;
        let views = pg.meter.views();
        let deck = self
            .playground_cursor()
            .and_then(|i| pg.look(pg.slots[i].id, &views).playing.map(|(d, _)| d))
            .unwrap_or(Deck::B);
        let song_bpm = self.nav.tempo.base_bpm().max(1.0);
        let ms = if big { NUDGE_BEAT * 60_000.0 / song_bpm } else { NUDGE_MS };
        let ms = if ahead { ms } else { -ms };
        if self.play_playground(|pg, song, out| pg.nudge(deck, ms, song, out)) {
            let way = if ahead { "ahead" } else { "behind" };
            self.flash(format!("deck {} nudged {way} {:.0} ms", deck.letter(), ms.abs()));
        } else {
            self.flash(format!("deck {} is not playing", deck.letter()));
        }
    }

    // ── Recording the set ──

    /// `b`: the set recorded from now — what the room hears — or stopped
    /// and kept.
    pub(crate) fn toggle_set_recording(&mut self) {
        let mut out = engine_build::Commands::new();
        if self.set_recorder.stop(&mut out).is_some() {
            self.send_built(|commands| commands.extend(out));
            self.nav.playground_screen.recording = None;
            let seconds = self.set_recorder.seconds();
            return self.flash(format!("the set stops at {} \u{b7} saving", clock_words(seconds)));
        }
        let (h, m, _) = phosphor_app::wall_clock::time(phosphor_app::wall_clock::now());
        let song = phosphor_app::export::default_name(self.session_path.as_deref(), phosphor_app::export::today());
        let stem = format!("{song}-set-{h:02}{m:02}");
        match self.set_recorder.start(&self.export_folder(), &stem, self.nav.sample_rate, &mut out) {
            Ok(kept) => {
                // The rings the mixer's end shares, held here, as an audio
                // track's are: the audio thread's drop is never their free.
                for part in kept.into_iter().flat_map(|keep| keep.into_parts()) {
                    self.audio_pins.hold_any(part);
                }
                self.send_built(|commands| commands.extend(out));
                self.nav.playground_screen.recording = Some(0.0);
                self.flash("recording the set \u{b7} b stops and keeps it");
            }
            Err(why) => self.flash(why),
        }
    }
}

/// How finely grid mode's strip is read: more columns than any terminal
/// has, so drawing only ever takes the loudest of a few.
const STRIP_PEAKS: usize = 512;
