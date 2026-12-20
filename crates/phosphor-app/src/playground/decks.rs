//! The two decks as the screen shows them, and the rules that make a set
//! of loops into a mix: where a launch lands, the automatic mix, and deck
//! B taking over as A when A runs out.
//!
//! The engine's players never change places — moving a playing loop from
//! one to the other would cut it. The screen's names for them do: when
//! deck A runs out with B playing, the engine's B is called A from then
//! on and the crossfader is drawn from the new A's side, so nothing that
//! sounds moves. Everything here speaks in the screen's decks and asks
//! [`PlaygroundState::player_of`] for the engine's player.

use std::time::Instant;

use phosphor_core::mixer::playground::{PlayerId, PlaygroundCommand, Views};
use phosphor_core::mixer::MixerCommand;
use phosphor_core::transport::Transport;

use super::{PlaygroundState, SlotSource, Song};
use crate::engine_build::Commands;

/// The lengths an automatic mix can take, in bars.
pub const MIX_BARS: [u32; 5] = [1, 2, 4, 8, 16];

/// Eight bars, a phrase: shorter sounds like a cut.
pub const DEFAULT_MIX_BARS: u32 = 8;

/// A mix length held to the ones offered: a session's number that is not
/// one of them becomes the nearest that is.
#[must_use]
pub fn mix_bars_held(bars: u32) -> u32 {
    MIX_BARS.into_iter().min_by_key(|b| b.abs_diff(bars)).unwrap_or(DEFAULT_MIX_BARS)
}

/// How near an end the crossfader has to be for the deck at the other end
/// to be out of the mix — about −22 dB at the equal-power law. Anywhere
/// between, both decks are on air and a launch may cut neither.
const OFF_AIR: f32 = 0.05;

/// The last stretch of a loop played once, in seconds, over which its
/// circle warns that it is about to end — or its last [`WARN_BARS`] bars,
/// whichever is longer: the moment a DJ brings the next one in.
const WARN_SECONDS: f64 = 30.0;
const WARN_BARS: f64 = 4.0;

/// One of the two decks, by the screen's name for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deck {
    A,
    B,
}

impl Deck {
    pub const BOTH: [Deck; 2] = [Deck::A, Deck::B];

    #[must_use]
    pub fn letter(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
        }
    }
}

/// The automatic mix under way.
#[derive(Debug, Clone, Copy)]
pub(super) struct AutoMix {
    /// The engine's player faded in.
    into: PlayerId,
    /// The crossfader's travel, in the engine's terms.
    from: f32,
    to: f32,
    seconds: f64,
    /// When the deck faded in was first heard: the fade waits for a
    /// launch still waiting for its bar.
    began: Option<Instant>,
}

/// What a circle is doing this frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Look {
    /// Playing on a deck, and how far through its loop, 0..1.
    pub playing: Option<(Deck, f32)>,
    /// Waiting for its quantum to start on a deck.
    pub waiting: Option<Deck>,
    /// In the cue's preview.
    pub cued: bool,
}

/// A deck as its strip draws it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeckView {
    /// The circle on it.
    pub index: usize,
    /// Sounding, rather than waiting for its quantum.
    pub playing: bool,
    /// A stop is waiting for its quantum.
    pub stopping: bool,
    pub phase: f32,
    pub seconds_left: f64,
}

impl PlaygroundState {
    /// The engine's player behind `deck`.
    #[must_use]
    pub fn player_of(&self, deck: Deck) -> PlayerId {
        if (deck == Deck::A) != self.swapped {
            PlayerId::A
        } else {
            PlayerId::B
        }
    }

    /// The crossfader as the screen draws it: 0 at deck A's end.
    #[must_use]
    pub fn shown_crossfader(&self) -> f32 {
        self.engine_x(self.crossfader)
    }

    /// A position from deck A's end in the engine's terms, and back: the
    /// same flip both ways.
    fn engine_x(&self, x: f32) -> f32 {
        if self.swapped {
            1.0 - x
        } else {
            x
        }
    }

    /// The player's hand on the crossfader, `x` from deck A's end. An
    /// automatic mix under way gives way to it: a DJ who touches the fader
    /// has taken it back.
    pub fn move_crossfader(&mut self, x: f32, out: &mut Commands) {
        self.mix = None;
        let x = self.engine_x(phosphor_core::mixer::playground::crossfader_position(x));
        self.set_crossfader(x, out);
    }

    /// Whether `player` has nothing on it and nothing still sounding — a
    /// deck stopped plays on to its quantum.
    fn is_idle(&self, player: PlayerId) -> bool {
        self.on(player).is_none() && self.meter.view(player).slot.is_none()
    }

    /// Whether either deck has something on it or still sounding: what the
    /// song's screen marks, so sound never plays from nowhere it shows.
    #[must_use]
    pub fn decks_playing(&self) -> bool {
        [PlayerId::A, PlayerId::B].into_iter().any(|p| !self.is_idle(p))
    }

    /// The circle `id` is, by its place in the grid.
    #[must_use]
    pub fn index_of(&self, id: u16) -> Option<usize> {
        self.slots.iter().position(|s| s.id == id)
    }

    /// Launch circle `index`, as a click on it does. Again on the deck it
    /// is already on, from the top at its quantum, as a pad pressed again;
    /// into a quiet playground on deck A with the crossfader brought to A,
    /// so a lone loop is always heard; else onto the deck that is off air
    /// ([`PlaygroundState::launch`]) — refused while both are on air, so
    /// nothing being heard is ever cut. Answers the deck.
    pub fn launch_circle(&mut self, index: usize, song: Song, out: &mut Commands) -> Result<Deck, String> {
        let id = self.slots.get(index).ok_or_else(|| "no such circle".to_string())?.id;
        if let Some(deck) = Deck::BOTH.into_iter().find(|&d| self.on(self.player_of(d)) == Some(id)) {
            self.launch_on(index, self.player_of(deck), song, out)?;
            return Ok(deck);
        }
        if Deck::BOTH.into_iter().all(|d| self.is_idle(self.player_of(d))) {
            self.launch_on(index, PlayerId::A, song, out)?;
            (self.swapped, self.mix) = (false, None);
            if self.crossfader != 0.0 {
                self.set_crossfader(0.0, out);
            }
            return Ok(Deck::A);
        }
        let both = self.on(PlayerId::A).is_some() && self.on(PlayerId::B).is_some();
        let on_air = self.crossfader > OFF_AIR && self.crossfader < 1.0 - OFF_AIR;
        // A track on a deck changes clip there, which cuts nothing new.
        let track_on_deck = self
            .track_of(id)
            .is_some_and(|t| [PlayerId::A, PlayerId::B].into_iter().any(|p| self.on(p).and_then(|s| self.track_of(s)) == Some(t)));
        if both && on_air && !track_on_deck {
            return Err("both decks are on air \u{b7} move the fader or x stops one".into());
        }
        let player = self.launch(index, song, out)?;
        Ok(if player == self.player_of(Deck::A) { Deck::A } else { Deck::B })
    }

    /// Stop `deck` at its quantum.
    pub fn stop_deck(&mut self, deck: Deck, out: &mut Commands) {
        self.mix = None;
        self.stop(self.player_of(deck), out);
    }

    /// Stop every player holding circle `index` — a deck, the cue's
    /// preview. Answers whether any was.
    pub fn stop_circle(&mut self, index: usize, out: &mut Commands) -> bool {
        let Some(id) = self.slots.get(index).map(|s| s.id) else { return false };
        let holding: Vec<PlayerId> = PlayerId::ALL.into_iter().filter(|&p| self.on(p) == Some(id)).collect();
        for &player in &holding {
            if !player.cue_only() {
                self.mix = None;
            }
            self.stop(player, out);
        }
        !holding.is_empty()
    }

    /// Both decks off at their quantum; the preview too.
    pub fn stop_decks(&mut self, out: &mut Commands) {
        self.mix = None;
        for player in PlayerId::ALL {
            if self.on(player).is_some() {
                self.stop(player, out);
            }
        }
    }

    /// Flip `deck`'s cue switch. Answers whether it is on now.
    pub fn toggle_deck_cue(&mut self, deck: Deck, out: &mut Commands) -> bool {
        let player = self.player_of(deck);
        let on = !self.cued[player.index()];
        self.cue_deck(player, on, out);
        on
    }

    /// Push `deck`'s loop `ms` milliseconds ahead (behind, negative) — a
    /// DJ's nudge for a loop drifting off the beat, for this play only:
    /// the circle's own downbeat is grid mode's. Answers whether a loop
    /// was there to push.
    pub fn nudge(&mut self, deck: Deck, ms: f64, song: Song, out: &mut Commands) -> bool {
        let player = self.player_of(deck);
        if self.meter.view(player).slot.is_none() {
            return false;
        }
        let ticks = ms / 1000.0 * song.tempo.base_bpm() / 60.0 * Transport::PPQ as f64;
        out.push(MixerCommand::Playground(PlaygroundCommand::Nudge { player, ticks }));
        true
    }

    /// Whether `deck`'s cue switch is on.
    #[must_use]
    pub fn deck_cued(&self, deck: Deck) -> bool {
        self.cued[self.player_of(deck).index()]
    }

    /// The automatic mix: the crossfader carried from where it is to deck
    /// B's end over [`PlaygroundState::mix_bars`], from the moment B is
    /// heard; at the end deck A is stopped, and B becomes A. Pressed again
    /// while it runs, it stops where it is. Answers whether one runs now.
    pub fn toggle_mix(&mut self, song: Song) -> Result<bool, String> {
        if self.mix.take().is_some() {
            return Ok(false);
        }
        let into = self.player_of(Deck::B);
        if self.on(into).is_none() {
            return Err("deck B is empty \u{b7} launch a circle onto B first".into());
        }
        if self.on(self.player_of(Deck::A)).is_none() {
            return Err("deck A is empty \u{b7} B plays on its own".into());
        }
        self.begin_mix(self.mix_bars, song);
        Ok(true)
    }

    /// An automatic mix into deck B over `bars`, from the moment B is
    /// heard: `m`'s, and a chain's link's.
    pub(super) fn begin_mix(&mut self, bars: u32, song: Song) {
        let bar_ticks = song.tempo.signature_at(0).bar_ticks();
        let seconds = self.seconds(i64::from(bars) * bar_ticks, song);
        let into = self.player_of(Deck::B);
        self.mix = Some(AutoMix { into, from: self.crossfader, to: self.engine_x(1.0), seconds, began: None });
    }

    /// How far the automatic mix has come, 0..1 — 0 while deck B waits for
    /// its bar — or `None` when none runs.
    #[must_use]
    pub fn mix_progress(&self, now: Instant) -> Option<f32> {
        let mix = self.mix?;
        Some(mix.began.map_or(0.0, |began| {
            (now.saturating_duration_since(began).as_secs_f64() / mix.seconds.max(1e-3)).min(1.0) as f32
        }))
    }

    /// Once a frame, after [`PlaygroundState::follow`]: a chain carried on
    /// and a rehearsal gone round again (see [`super::chain`]), the
    /// automatic mix carried on, and deck B made A when A has run out.
    /// Answers what the player should be told.
    pub fn tick(&mut self, now: Instant, song: Song, out: &mut Commands) -> Option<String> {
        let chained = self.follow_chain(song, out);
        self.follow_rehearsal(song, out);
        if let Some(mut mix) = self.mix {
            let on = self.on(mix.into);
            let heard = on.is_some() && self.meter.view(mix.into).slot == on;
            if on.is_none() {
                self.mix = None;
            } else if heard || mix.began.is_some() {
                let began = *mix.began.get_or_insert(now);
                let t = (now.saturating_duration_since(began).as_secs_f64() / mix.seconds.max(1e-3)).min(1.0) as f32;
                let x = mix.from + (mix.to - mix.from) * t;
                if t >= 1.0 || (x - self.crossfader).abs() > 1e-4 {
                    self.set_crossfader(x, out);
                }
                self.mix = (t < 1.0).then_some(mix);
                if t >= 1.0 {
                    // Silent at the fader's far end already; stopped so
                    // that B can become A.
                    let faded = if mix.into == PlayerId::A { PlayerId::B } else { PlayerId::A };
                    self.stop(faded, out);
                }
            }
        }
        self.take_over(out).or(chained)
    }

    /// Deck A has run out — played once to its end, or stopped — with B
    /// playing: B becomes A, the crossfader drawn from its side. A lone
    /// deck is always heard, so the fader is brought to it when it is not
    /// there already; nothing else is sounding for that to jump.
    fn take_over(&mut self, out: &mut Commands) -> Option<String> {
        let (a, b) = (self.player_of(Deck::A), self.player_of(Deck::B));
        if self.mix.is_some() || !self.is_idle(a) || self.on(b).is_none() {
            return None;
        }
        self.swapped = !self.swapped;
        let x = self.engine_x(0.0);
        if self.crossfader != x {
            self.set_crossfader(x, out);
        }
        Some("deck B is now deck A \u{b7} launch the next onto B".into())
    }

    /// What circle `id` is doing, read off the engine's `views` of the
    /// three players — a lookup each.
    #[must_use]
    pub fn look(&self, id: u16, views: &Views) -> Look {
        let mut look = Look::default();
        for deck in Deck::BOTH {
            let player = self.player_of(deck);
            let view = &views[player.index()];
            if view.slot == Some(id) {
                look.playing = Some((deck, view.phase));
            }
            let given = self.on(player) == Some(id) && view.slot != Some(id);
            if view.queued == Some(Some(id)) || given {
                look.waiting = Some(deck);
            }
        }
        look.cued = [PlayerId::Preview, PlayerId::Next]
            .into_iter()
            .any(|p| views[p.index()].slot == Some(id) || self.on(p) == Some(id));
        look
    }

    /// What `deck` holds, as its strip draws it — the circle playing, or
    /// the one waiting to — or `None` when it is empty.
    #[must_use]
    pub fn deck_view(&self, deck: Deck, views: &Views, song: Song) -> Option<DeckView> {
        let player = self.player_of(deck);
        let view = &views[player.index()];
        let id = view.slot.or(self.on(player))?;
        let index = self.index_of(id)?;
        let playing = view.slot == Some(id);
        let phase = if playing { view.phase } else { 0.0 };
        Some(DeckView {
            index,
            playing,
            stopping: playing && self.on(player).is_none(),
            phase,
            seconds_left: self.seconds_left(index, phase, song),
        })
    }

    /// `ticks` at the song's tempo, in seconds.
    fn seconds(&self, ticks: i64, song: Song) -> f64 {
        ticks as f64 / Transport::PPQ as f64 * 60.0 / song.tempo.base_bpm().max(1.0)
    }

    /// How long circle `index` has left of its time round from `phase`.
    #[must_use]
    pub fn seconds_left(&self, index: usize, phase: f32, song: Song) -> f64 {
        let ticks = self.loop_ticks(index, song).unwrap_or(0) as f64 * f64::from(1.0 - phase.clamp(0.0, 1.0));
        self.seconds(ticks as i64, song)
    }

    /// Whether circle `index`, with `seconds_left`, is about to end: it
    /// plays once, and is in its last stretch.
    #[must_use]
    pub fn ending(&self, index: usize, seconds_left: f64, song: Song) -> bool {
        let bar = self.seconds(song.tempo.signature_at(0).bar_ticks(), song);
        self.slots.get(index).is_some_and(|s| s.once) && seconds_left <= WARN_SECONDS.max(WARN_BARS * bar)
    }

    /// Circle `index`'s tempo: a file's own, a clip's the song's.
    #[must_use]
    pub fn bpm_of(&self, index: usize, song: Song) -> f64 {
        match self.slots.get(index).map(|s| &s.source) {
            Some(SlotSource::File { bpm, .. }) => *bpm,
            _ => song.tempo.base_bpm(),
        }
    }

    /// Circle `index`'s length in bars.
    #[must_use]
    pub fn bars_of(&self, index: usize, song: Song) -> f64 {
        let bar = song.tempo.signature_at(0).bar_ticks().max(1);
        self.loop_ticks(index, song).unwrap_or(0) as f64 / bar as f64
    }
}

/// Seconds as the screen shows a time left: `m:ss`.
#[must_use]
pub fn clock_words(seconds: f64) -> String {
    let whole = seconds.max(0.0).ceil() as u64;
    format!("{}:{:02}", whole / 60, whole % 60)
}
