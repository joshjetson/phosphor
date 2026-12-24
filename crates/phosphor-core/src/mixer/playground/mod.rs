//! The playground's engine: loops played live — audio files and song
//! tracks — on two decks and a cue-only preview, the decks mixed into the
//! master through a crossfader and any of the three heard on the cue.
//!
//! # Time
//!
//! The playground keeps a clock of its own, in ticks at the song's tempo,
//! because it plays while the song is stopped: a DJ set does not run the
//! arrangement under it. With the song stopped, the first launch into an
//! idle playground starts at once and puts bar one there; every launch
//! after it waits for the next quantum of that clock. With the song
//! rolling, a launch waits for the song's own next quantum instead, so a
//! loop lands on the song's bar; what is already playing keeps its phase.
//!
//! A player is *tick-locked*: where it reads its loop is its phase in
//! ticks since it started, mapped onto the loop's length in its buffer. So
//! a loop stays on the bar whatever the block size, the tempo, or the
//! buffer it is given — a stretch render for the song's tempo, or the
//! recording itself, which then plays repitched to fit (see the app's
//! `playground::follow`).
//!
//! # Signal
//!
//! ```text
//! deck A ──┬─ × cos(x·π/2) ─┐
//!          └─ cue? ───────┐ ├─ master (before its inserts)
//! deck B ──┬─ × sin(x·π/2) ┼┘
//!          └─ cue? ───────┤
//! preview ────────────────┴─ cue
//! ```
//!
//! A song track a player holds sums its strip, post-fader, into that
//! player's buffer instead of the master; its sends still reach the buses.
//! Each player's buffer then runs through the chain of the circle it plays
//! — the circle's own effects, after a track's — before the crossfader and
//! the cue (see [`fx`]).
//!
//! # Real time
//!
//! Every buffer is sized when the mixer is built. A command carries its
//! sound by value — an `Arc` onto a buffer the screen keeps, so taking it
//! and dropping the one it replaces are refcounts. Idle, the playground
//! costs an addition and its meter's nine stores a block.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use phosphor_plugin::sample::SamplePcm;
use phosphor_plugin::MidiEvent;

use crate::clip::MidiClip;
use crate::tempo_map::{Signature, TempoMap};

use super::audio_clips::Clock;

mod clock;
mod fx;
mod player;
#[cfg(test)]
mod fx_tests;

pub use fx::{holder, Holders, LoopFx, HOLDERS};
#[cfg(test)]
mod tests;
#[cfg(test)]
mod set_tests;

use clock::{Mark, Now};
use player::Player;

/// Which of the four players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerId {
    A,
    B,
    /// Heard on the cue only, never on the master: a slot listened to
    /// before it goes on a deck — and, rehearsing a link, the loop it
    /// leaves.
    Preview,
    /// The cue's second player, only ever a rehearsal's: the loop a link
    /// goes into, mixed in on the cue alone. See
    /// [`PlaygroundCommand::Rehearse`].
    Next,
}

impl PlayerId {
    pub const COUNT: usize = 4;
    pub const ALL: [PlayerId; Self::COUNT] = [PlayerId::A, PlayerId::B, PlayerId::Preview, PlayerId::Next];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
            Self::Preview => 2,
            Self::Next => 3,
        }
    }

    /// Whether this player is heard on the cue alone.
    #[must_use]
    pub const fn cue_only(self) -> bool {
        matches!(self, Self::Preview | Self::Next)
    }
}

/// Every player's view, by [`PlayerId::index`].
pub type Views = [PlayerView; PlayerId::COUNT];

/// What a launch waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Quantum {
    /// At once.
    None,
    Beat,
    #[default]
    Bar,
    TwoBars,
    FourBars,
}

impl Quantum {
    pub const ALL: [Quantum; 5] = [Quantum::None, Quantum::Beat, Quantum::Bar, Quantum::TwoBars, Quantum::FourBars];

    /// The word on the screen and in the session.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Beat => "beat",
            Self::Bar => "bar",
            Self::TwoBars => "2 bars",
            Self::FourBars => "4 bars",
        }
    }

    /// The quantum a word names; anything unknown is a bar.
    #[must_use]
    pub fn from_label(word: &str) -> Self {
        Self::ALL.into_iter().find(|q| q.label() == word).unwrap_or_default()
    }

    /// Its length in ticks under `sig`; none for [`Quantum::None`].
    #[must_use]
    pub fn ticks(self, sig: Signature) -> Option<i64> {
        match self {
            Self::None => None,
            Self::Beat => Some(sig.beat_ticks()),
            Self::Bar => Some(sig.bar_ticks()),
            Self::TwoBars => Some(2 * sig.bar_ticks()),
            Self::FourBars => Some(4 * sig.bar_ticks()),
        }
    }
}

/// An audio loop as a player reads it.
#[derive(Debug, Clone)]
pub struct LoopAudio {
    pub pcm: Arc<SamplePcm>,
    /// The frame of `pcm` the loop starts on.
    pub start: f64,
    /// One time round the loop, in `pcm`'s own frames: what its
    /// `loop_ticks` are stretched or squeezed onto.
    pub frames: f64,
}

/// What a player plays.
#[derive(Debug, Clone)]
pub enum Sound {
    Audio(LoopAudio),
    /// A song track's instrument playing one of its clips, looped.
    Track { track_id: usize, clip_index: usize },
}

/// One slot's sound, as a launch hands it over.
#[derive(Debug, Clone)]
pub struct Source {
    /// The slot it came from, for the screen and for [`PlaygroundCommand::Refresh`].
    pub slot: u16,
    pub sound: Sound,
    /// One time round, in ticks. At least one.
    pub loop_ticks: i64,
    /// Play once and stop, rather than loop.
    pub once: bool,
}

/// What the screen asks of the playground. Carried by
/// [`super::MixerCommand::Playground`].
#[derive(Debug, Clone)]
pub enum PlaygroundCommand {
    /// Play `source` on `player` from the next quantum — at once into an
    /// idle playground, and on the preview at once, phase-aligned.
    Launch { player: PlayerId, source: Source },
    /// Stop `player` at the next quantum (the preview at once).
    Stop { player: PlayerId },
    /// Stop `player` now, with the short fade: its circle was deleted, and
    /// a deck playing a circle that is gone would be sound from nowhere.
    Cut { player: PlayerId },
    /// A slot's sound changed under it — a stretch render landed: every
    /// player holding the slot carries on, in phase, on the new one.
    Refresh { slot: u16, sound: Sound },
    /// The crossfader, 0 (all A) to 1 (all B).
    Crossfader(f32),
    /// A deck's cue switch. The preview is always on the cue.
    Cue { player: PlayerId, on: bool },
    Quantum(Quantum),
    /// Everything off now, with the short fade: a song closing.
    StopAll,
    /// Rehearse a link on the cue alone, at its real timing: `from` on the
    /// preview from `lead_ticks` before its tick `point_ticks`, `into` on
    /// [`PlayerId::Next`] from that point, the cue carried from one to the
    /// other over `mix_ticks` by the decks' own equal-power law, and both
    /// let go `tail_ticks` after. Neither ever reaches the master.
    Rehearse { from: Source, into: Source, lead_ticks: i64, point_ticks: i64, mix_ticks: i64, tail_ticks: i64 },
    /// Push `player`'s loop `ticks` ahead (or behind, negative) of where
    /// it is: a DJ's nudge for a loop that has drifted off the beat. The
    /// jump is crossfaded over the cut's few milliseconds, never a click.
    Nudge { player: PlayerId, ticks: f64 },
    /// Launch `source` on `player` `ticks_into` ticks after the start of
    /// the loop `after` plays — a chain's next, placed by the loop it
    /// follows rather than by a quantum, so it comes in where that loop's
    /// transition is to the frame, as its rehearsal did. Sent early; it
    /// waits, following the loop it is placed by if that is nudged, and
    /// goes on waiting if that loop goes first — the sender takes it. With
    /// `mix`, the crossfader is carried to `.0` over `.1` ticks from that
    /// moment — see [`PlaygroundCommand::MixInto`].
    ///
    /// `placement` names it — never zero, the same when it is placed
    /// again: one sent
    /// after the launch it names has begun is dropped, so an edit that
    /// crosses the moment on its way never restarts what the room hears.
    LaunchAt { player: PlayerId, source: Source, after: PlayerId, ticks_into: i64, mix: Option<(f32, i64)>, placement: u32 },
    /// The placed launch `placement` taken back from `player` — while it
    /// still waits; one that has begun stays.
    Unplace { player: PlayerId, placement: u32 },
    /// The crossfader carried to `to` over `ticks`, from the moment `into`
    /// is heard (at once when it is): the automatic mix, on the audio
    /// thread's clock, by the law a rehearsal crosses its two by. At its
    /// end the other deck, silent now, is let go. A hand on the
    /// crossfader stops it where it is.
    MixInto { into: PlayerId, to: f32, ticks: i64 },
}

/// A player as the screen sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerView {
    pub slot: Option<u16>,
    /// Waiting for its quantum: a slot, or a stop (`Some(None)`).
    pub queued: Option<Option<u16>>,
    /// Where the playing loop is, 0..1: the ring that drains.
    pub phase: f32,
    /// Ticks since the playing loop started — its times round and where
    /// in this one, from its true start, nudges and all.
    pub ticks: f32,
}

/// What the audio thread says about the players, read by the screen: four
/// atomics a player, and the crossfader and the automatic mix's progress,
/// written once a block.
#[derive(Debug)]
pub struct PlaygroundMeter {
    players: [MeterSlot; PlayerId::COUNT],
    crossfader: AtomicU32,
    /// The automatic mix's progress, 0..1; below zero while none runs.
    mix: AtomicU32,
}

impl Default for PlaygroundMeter {
    fn default() -> Self {
        Self { players: Default::default(), crossfader: AtomicU32::new(0), mix: AtomicU32::new((-1.0f32).to_bits()) }
    }
}

#[derive(Debug, Default)]
struct MeterSlot {
    /// The slot playing, plus one; zero for none.
    slot: AtomicU32,
    /// The slot waiting, plus two; one for a stop waiting; zero for none.
    queued: AtomicU32,
    phase: AtomicU32,
    ticks: AtomicU32,
    /// The last placed launch it began, by its placement; zero for none.
    landed: AtomicU32,
}

impl PlaygroundMeter {
    /// Every player's view at once: what a frame of the screen reads.
    #[must_use]
    pub fn views(&self) -> Views {
        PlayerId::ALL.map(|p| self.view(p))
    }

    #[must_use]
    pub fn view(&self, player: PlayerId) -> PlayerView {
        let m = &self.players[player.index()];
        let slot = m.slot.load(Ordering::Relaxed);
        let queued = m.queued.load(Ordering::Relaxed);
        PlayerView {
            slot: slot.checked_sub(1).map(|s| s as u16),
            queued: match queued {
                0 => None,
                1 => Some(None),
                q => Some(Some((q - 2) as u16)),
            },
            phase: f32::from_bits(m.phase.load(Ordering::Relaxed)),
            ticks: f32::from_bits(m.ticks.load(Ordering::Relaxed)),
        }
    }

    /// The placement of the last placed launch `player` began (see
    /// [`PlaygroundCommand::LaunchAt`]); zero for none.
    #[must_use]
    pub fn landed(&self, player: PlayerId) -> u32 {
        self.players[player.index()].landed.load(Ordering::Relaxed)
    }

    /// The crossfader as the audio thread has it — an automatic mix's
    /// moving included.
    #[must_use]
    pub fn crossfader(&self) -> f32 {
        f32::from_bits(self.crossfader.load(Ordering::Relaxed))
    }

    /// How far the automatic mix running has come, 0..1.
    #[must_use]
    pub fn mix(&self) -> Option<f32> {
        Some(f32::from_bits(self.mix.load(Ordering::Relaxed))).filter(|m| *m >= 0.0)
    }

    fn publish(&self, player: usize, view: PlayerView) {
        let m = &self.players[player];
        m.slot.store(view.slot.map_or(0, |s| u32::from(s) + 1), Ordering::Relaxed);
        m.queued.store(
            match view.queued {
                None => 0,
                Some(None) => 1,
                Some(Some(s)) => u32::from(s) + 2,
            },
            Ordering::Relaxed,
        );
        m.phase.store(view.phase.to_bits(), Ordering::Relaxed);
        m.ticks.store(view.ticks.to_bits(), Ordering::Relaxed);
    }
}

/// Where the song is, for a launch that waits for its grid: present only
/// while the song rolls.
#[derive(Clone, Copy)]
pub(crate) struct SongAt<'a> {
    pub position: i64,
    pub residual: u64,
    pub clock: Clock<'a>,
    pub map: &'a TempoMap,
}

/// The facts of one block the playground is played against.
pub(crate) struct Block<'a> {
    pub frames: usize,
    pub sample_rate: u32,
    /// The tempo the playground runs at, in hundredths of a BPM.
    pub centibpm: u32,
    /// What the playground's own clock counts its bars in: the song's
    /// first signature — it plays while the song is stopped, with no
    /// playhead to read a later one at.
    pub signature: Signature,
    pub song: Option<SongAt<'a>>,
}

/// A player's buffers, left and right.
pub(crate) type Stereo<'a> = (&'a mut [f32], &'a mut [f32]);

/// The fade every cut in a player's sound gets, in milliseconds — the
/// same few an audio clip's edges get.
const FADE_MS: f64 = super::audio_clips::CLIP_FADE_MS;

/// A rehearsal under way, on the cue's two players: where on the clock the
/// loop it goes into starts, how long the mix is, and when it all ends.
#[derive(Debug, Clone, Copy)]
struct Rehearsal {
    into_at: Mark,
    mix_ticks: i64,
    end_at: i64,
}

/// A launch placed rather than quantised.
#[derive(Debug, Clone, Copy)]
enum Pin {
    /// Its loop's tick zero at `start`, sounding from `at`: a rehearsal's
    /// two launches.
    Fixed { start: Mark, at: Mark },
    /// Its loop's tick zero, and its first sound, `ticks` after the tick
    /// zero of the loop player `after` plays: a chain's next, by its
    /// placement.
    After { after: usize, ticks: i64, placement: u32 },
}

/// The automatic mix under way: the crossfader carried from where it was
/// when `into` was first heard, at `began`, to `to` over `ticks`.
#[derive(Debug, Clone, Copy)]
struct Fade {
    into: usize,
    to: f32,
    ticks: i64,
    began: Option<(Mark, f32)>,
}

pub struct Playground {
    players: [Player; PlayerId::COUNT],
    /// The launches placed rather than quantised, by player, until they
    /// land.
    pins: [Option<Pin>; PlayerId::COUNT],
    /// By player, the placement of the last placed launch it began.
    landed: [u32; PlayerId::COUNT],
    rehearsal: Option<Rehearsal>,
    fade: Option<Fade>,
    /// The clock, in ticks since bar one, and the tempo it runs at this
    /// block. See [`clock`].
    clock: Now,
    quantum: Quantum,
    /// Where the crossfader is going and where the last block left it:
    /// a move is ramped across one block, never a step.
    crossfader: f32,
    crossfader_was: f32,
    meter: Arc<PlaygroundMeter>,
}

impl Playground {
    pub(crate) fn new(sample_rate: u32, max_frames: usize) -> Self {
        Self {
            players: std::array::from_fn(|_| {
                let fade = (FADE_MS * 1e-3 * f64::from(sample_rate)).max(1.0);
                Player::new(max_frames, fade, fx::PlayerFx::new(max_frames, sample_rate))
            }),
            pins: [None; PlayerId::COUNT],
            landed: [0; PlayerId::COUNT],
            rehearsal: None,
            fade: None,
            clock: Now { mark: Mark::default(), centibpm: 12_000, rate: sample_rate },
            quantum: Quantum::default(),
            crossfader: 0.0,
            crossfader_was: 0.0,
            meter: Arc::new(PlaygroundMeter::default()),
        }
    }

    pub(crate) fn meter(&self) -> Arc<PlaygroundMeter> {
        Arc::clone(&self.meter)
    }

    pub(crate) fn set_meter(&mut self, meter: Arc<PlaygroundMeter>) {
        self.meter = meter;
    }

    fn active(&self) -> bool {
        self.players.iter().any(Player::active)
    }

    pub(crate) fn apply(&mut self, command: PlaygroundCommand) {
        match command {
            PlaygroundCommand::Launch { player, source } => {
                self.taken_over(player);
                if !self.track_taken(player, &source) {
                    self.players[player.index()].queue(Some(source));
                }
            }
            PlaygroundCommand::LaunchAt { player, source, after, ticks_into, mix, placement } => {
                if self.landed[player.index()] == placement {
                    return;
                }
                self.taken_over(player);
                if !self.track_taken(player, &source) {
                    self.pins[player.index()] = Some(Pin::After { after: after.index(), ticks: ticks_into, placement });
                    self.players[player.index()].queue(Some(source));
                    // Begun on the very tick it lands.
                    if let Some((to, ticks)) = mix {
                        self.fade = Some(Fade { into: player.index(), to: crossfader_position(to), ticks: ticks.max(1), began: None });
                    }
                }
            }
            PlaygroundCommand::Unplace { player, placement } => {
                // Placed only on an empty deck: off at once, no stop left
                // waiting for a quantum.
                if matches!(self.pins[player.index()], Some(Pin::After { placement: p, .. }) if p == placement) {
                    self.taken_over(player);
                    self.players[player.index()].stop_now();
                }
            }
            PlaygroundCommand::Stop { player } => {
                self.taken_over(player);
                self.players[player.index()].queue(None);
            }
            PlaygroundCommand::Cut { player } => {
                self.taken_over(player);
                self.players[player.index()].stop_now();
            }
            PlaygroundCommand::Rehearse { from, into, lead_ticks, point_ticks, mix_ticks, tail_ticks } => {
                self.end_rehearsal();
                let now = self.clock.mark;
                let shift = |ticks: i64| Mark { tick: now.tick + ticks, residual: now.residual };
                let into_at = shift(lead_ticks.max(0));
                let (preview, next) = (PlayerId::Preview, PlayerId::Next);
                // One track, one player, as for a launch: a track a deck
                // holds stays with it, and the same track into itself
                // rehearses the loop it leaves alone.
                if !self.track_taken(preview, &from) {
                    self.pins[preview.index()] = Some(Pin::Fixed { start: shift(lead_ticks - point_ticks), at: now });
                    self.players[preview.index()].queue(Some(from));
                }
                if !self.track_taken(next, &into) {
                    self.pins[next.index()] = Some(Pin::Fixed { start: into_at, at: into_at });
                    self.players[next.index()].queue(Some(into));
                }
                let mix_ticks = mix_ticks.max(1);
                self.rehearsal = Some(Rehearsal { into_at, mix_ticks, end_at: into_at.tick + mix_ticks + tail_ticks.max(0) });
            }
            PlaygroundCommand::MixInto { into, to, ticks } => self.begin_fade(into.index(), to, ticks),
            PlaygroundCommand::Nudge { player, ticks } => {
                let now = self.clock;
                self.players[player.index()].nudge(ticks, now);
            }
            PlaygroundCommand::Refresh { slot, sound } => {
                for player in &mut self.players {
                    player.refresh(slot, &sound);
                }
            }
            // A hand on the crossfader takes it from the automatic mix.
            PlaygroundCommand::Crossfader(x) => {
                self.fade = None;
                self.crossfader = crossfader_position(x);
            }
            PlaygroundCommand::Cue { player, on } => self.players[player.index()].cued = on,
            PlaygroundCommand::Quantum(q) => self.quantum = q,
            PlaygroundCommand::StopAll => {
                self.end_rehearsal();
                self.fade = None;
                self.pins = [None; PlayerId::COUNT];
                for player in &mut self.players {
                    player.stop_now();
                    player.fx.let_go();
                }
            }
        }
    }

    /// Whether `source`'s track is one another player holds or is about
    /// to: one track, one player — its strip can only sum into one buffer.
    /// The screen refuses with words; this is the guard.
    fn track_taken(&self, player: PlayerId, source: &Source) -> bool {
        match source.sound {
            Sound::Track { track_id, .. } => {
                self.players.iter().enumerate().any(|(i, p)| i != player.index() && p.claims_track(track_id))
            }
            Sound::Audio(_) => false,
        }
    }

    /// A player told something new: what was placed for it goes, and a
    /// cue player's rehearsal ends.
    fn taken_over(&mut self, player: PlayerId) {
        if player.cue_only() {
            self.end_rehearsal();
        }
        self.pins[player.index()] = None;
        // A mix into a deck told something else is no mix.
        if self.fade.is_some_and(|f| f.into == player.index()) {
            self.fade = None;
        }
    }

    /// The rehearsal over: its launches unplaced, its second player let
    /// go — the preview is the caller's to replace or stop.
    fn end_rehearsal(&mut self) {
        if self.rehearsal.take().is_some() {
            self.players[PlayerId::Next.index()].stop_now();
        }
        for player in [PlayerId::Preview, PlayerId::Next] {
            self.pins[player.index()] = None;
        }
    }

    /// The automatic mix into player `into`: begun now if it is heard,
    /// else the moment it lands.
    fn begin_fade(&mut self, into: usize, to: f32, ticks: i64) {
        let heard = self.players[into].started().is_some() && !self.players[into].waiting();
        let began = heard.then_some((self.clock.mark, self.crossfader));
        self.fade = Some(Fade { into, to: crossfader_position(to), ticks: ticks.max(1), began });
    }

    /// The automatic mix carried to the end of this block: begun when its
    /// deck lands, on the very tick its loop starts, from wherever the
    /// crossfader then is; at its end the deck it left — silent at the
    /// fader's far end — let go.
    fn follow_fade(&mut self, frames: usize) {
        let Some(mut fade) = self.fade else { return };
        let player = &self.players[fade.into];
        let (began, from) = match fade.began {
            Some(began) => began,
            None => match player.started().filter(|_| !player.waiting()) {
                // From the tick its loop starts — or, landed late with that
                // tick behind it, from now: a mix never jumps in part done.
                Some(start) => {
                    let began = if self.clock.since(start) > 0.0 { self.clock.mark } else { start };
                    *fade.began.insert((began, self.crossfader))
                }
                // Its deck let go before it was heard: no mix.
                None if !player.waiting() => {
                    self.fade = None;
                    return;
                }
                None => return,
            },
        };
        // Over by the top of this block: the deck it left, silent since
        // the last, let go now — never under the block that finishes it.
        if self.clock.since(began) >= fade.ticks as f64 {
            self.crossfader = fade.to;
            self.fade = None;
            if fade.into < 2 {
                self.players[1 - fade.into].stop_now();
            }
            return;
        }
        let end = self.clock.mark.shifted(frames as f64 * self.clock.per_frame(), self.clock.rate);
        let ticks_in = Now { mark: end, ..self.clock }.since(began);
        let t = (ticks_in / fade.ticks as f64).clamp(0.0, 1.0) as f32;
        self.crossfader = from + (fade.to - from) * t;
        self.fade = Some(fade);
    }

    /// A panic: every player silent at once, nothing waiting.
    pub(crate) fn reset(&mut self) {
        self.rehearsal = None;
        self.fade = None;
        self.pins = [None; PlayerId::COUNT];
        for player in &mut self.players {
            player.reset();
        }
    }

    /// Start a block: settle what starts and stops in it, and clear the
    /// players' buffers for what plays.
    pub(crate) fn begin_block(&mut self, block: &Block) {
        self.clock.centibpm = block.centibpm;
        self.clock.rate = block.sample_rate;
        // A rehearsal is heard once through: both its players let go at
        // its end, and the screen starts it again if it is to go round.
        if self.rehearsal.is_some_and(|r| self.clock.mark.tick >= r.end_at) {
            self.end_rehearsal();
            self.players[PlayerId::Preview.index()].stop_now();
        }
        // A tail ringing on a player with nothing playing still sounds.
        if !self.players.iter().any(Player::busy) && !self.players.iter().any(Player::waiting) {
            return;
        }
        // Into an idle playground a deck sets the clock: with the song
        // stopped, bar one is where it starts, at once; with the song
        // rolling, the clock takes the song's place in its bar, so this
        // launch, the ones after it and a preview share the song's grid.
        let idle = !self.active();
        if idle && self.players[..2].iter().any(Player::waiting) {
            self.clock.mark = match block.song {
                None => Mark::default(),
                Some(song) => {
                    let bar = song.map.bar_start(song.map.bar_at(song.position));
                    Mark { tick: song.position - bar, residual: song.residual }
                }
            };
        }
        for index in 0..self.players.len() {
            // Only a player with a change waiting needs to know when.
            let at = if self.players[index].waiting() { self.start_of(index, idle, block) } else { (self.clock.mark, u64::MAX) };
            self.players[index].begin(at, self.clock, block.frames);
            if !self.players[index].waiting() {
                if let Some(Pin::After { placement, .. }) = self.pins[index].take() {
                    self.landed[index] = placement;
                }
            }
        }
        self.follow_fade(block.frames);
    }

    /// Whether any player is playing on — not only fading out: what a
    /// stop of the song must spare.
    pub(crate) fn playing(&self) -> bool {
        self.players.iter().any(Player::playing)
    }

    /// Where a waiting launch or stop on player `index` happens: the mark
    /// its loop starts from, and how many frames from now that is.
    fn start_of(&self, index: usize, idle: bool, block: &Block) -> (Mark, u64) {
        let quantum = self.quantum.ticks(block.signature);
        let now = self.clock;
        match self.pins[index] {
            Some(Pin::Fixed { start, at }) => return (start, now.frames_to_mark(at)),
            Some(Pin::After { after, ticks, .. }) => {
                let leader = &self.players[after];
                return match leader.started() {
                    // Placed by the loop it follows, read afresh each block
                    // so a nudge of that loop carries it along.
                    Some(s) => {
                        let start = Mark { tick: s.tick + ticks, residual: s.residual };
                        (start, now.frames_to_mark(start))
                    }
                    // That loop is not on yet, or has gone before the
                    // moment: wait — for it, or for the screen, which
                    // takes a next whose leader went back.
                    None => (now.mark, u64::MAX),
                };
            }
            None => {}
        }
        if index == PlayerId::Preview.index() {
            // Phase-aligned: where it would be had it been launched on the
            // quantum before now — what a launch of it would then sound.
            return (quantum.map_or(now.mark, |q| Mark::at(now.last_multiple(q))), 0);
        }
        let Some(q) = quantum.filter(|_| !(idle && block.song.is_none())) else { return (now.mark, 0) };
        match block.song {
            Some(song) => {
                let frames = song_frames_to(song, self.quantum, block.sample_rate);
                (now.after(frames), frames)
            }
            None => {
                let target = now.next_multiple(q);
                (Mark::at(target), now.frames_to(target))
            }
        }
    }

    /// Pass one, for one track: the events of any player holding it.
    /// Answers nothing; writes into `events`, never past its capacity.
    pub(crate) fn track_events(&mut self, track_id: usize, clips: &[MidiClip], events: &mut Vec<MidiEvent>) {
        let now = self.clock;
        for player in &mut self.players {
            player.track_events(track_id, clips, events, now);
        }
    }

    /// Whether `track_id`'s arrangement clips are silenced this block — a
    /// player is playing one of its clips in their place, or letting one
    /// go: the arrangement comes back the block after a stop, not under
    /// its last notes.
    pub(crate) fn holds_arrangement(&self, track_id: usize) -> bool {
        self.players.iter().any(|p| p.sums_track(track_id))
    }

    /// The buffer `track_id`'s strip sums into this block, when a player
    /// holds it, and what its sends are scaled by: a deck's sends by the
    /// deck's crossfader share — a deck faded out is out of the reverb
    /// too — and the preview's not at all, for it is heard on the cue
    /// alone and the buses return into the main.
    pub(crate) fn track_sum(&mut self, track_id: usize, frames: usize) -> Option<(Stereo<'_>, f32)> {
        let x = self.crossfader;
        let (index, player) = self.players.iter_mut().enumerate().find(|(_, p)| p.sums_track(track_id))?;
        let sends = match index {
            0 => deck_a_gain(x),
            1 => deck_b_gain(x),
            _ => 0.0,
        };
        Some((player.buffers(frames), sends))
    }

    /// The audio loops into the players' buffers.
    pub(crate) fn render_audio(&mut self, frames: usize) {
        let now = self.clock;
        for player in &mut self.players {
            player.render_audio(frames, now);
        }
    }

    /// End the block: the decks through the crossfader into the master,
    /// the cued players into `cue`, the clock on. Answers whether anything
    /// was cued — the cue is left untouched when not.
    pub(crate) fn finish(&mut self, master: (&mut [f32], &mut [f32]), cue: (&mut [f32], &mut [f32]), frames: usize) -> bool {
        let active = self.active() || self.players.iter().any(Player::sounded);
        let mut cued = false;
        if active {
            let (master_l, master_r) = master;
            let (cue_l, cue_r) = cue;
            let (from, to) = (self.crossfader_was, self.crossfader);
            let per = 1.0 / frames.max(1) as f32;
            for (deck, gain) in [(0usize, deck_a_gain as fn(f32) -> f32), (1, deck_b_gain)] {
                let player = &self.players[deck];
                if !player.sounded() {
                    continue;
                }
                let (g0, g1) = (gain(from), gain(to));
                for i in 0..frames {
                    let g = g0 + (g1 - g0) * i as f32 * per;
                    master_l[i] += player.buf_l[i] * g;
                    master_r[i] += player.buf_r[i] * g;
                }
            }
            // A rehearsal's two players through the cue's own crossfade, at
            // the clock's ticks across the block, to the fraction — the
            // room's automatic mix reads the same — anything else whole.
            let rehearsal = self.rehearsal;
            let into = rehearsal.map_or(0.0, |r| self.clock.since(r.into_at));
            let ticks = (into, into + frames as f64 * self.clock.per_frame());
            let cue_gain = |index: usize, ticks_in: f64| match rehearsal {
                Some(r) if index >= PlayerId::Preview.index() => {
                    let x = (ticks_in / r.mix_ticks as f64).clamp(0.0, 1.0) as f32;
                    if index == PlayerId::Preview.index() { deck_a_gain(x) } else { deck_b_gain(x) }
                }
                _ => 1.0,
            };
            for (index, player) in self.players.iter().enumerate() {
                if !player.sounded() || !(player.cued || PlayerId::ALL[index].cue_only()) {
                    continue;
                }
                if !cued {
                    cue_l[..frames].fill(0.0);
                    cue_r[..frames].fill(0.0);
                    cued = true;
                }
                let (g0, g1) = (cue_gain(index, ticks.0), cue_gain(index, ticks.1));
                for i in 0..frames {
                    let g = g0 + (g1 - g0) * i as f32 * per;
                    cue_l[i] += player.buf_l[i] * g;
                    cue_r[i] += player.buf_r[i] * g;
                }
            }
        }
        self.crossfader_was = self.crossfader;
        self.clock.mark = self.clock.after(frames as u64);
        for (index, player) in self.players.iter_mut().enumerate() {
            player.end_block();
            // The meter is written every block, idle or not, so the
            // screen never reads a deck that has stopped as playing.
            self.meter.publish(index, player.view(self.clock));
            self.meter.players[index].landed.store(self.landed[index], Ordering::Relaxed);
        }
        self.meter.crossfader.store(self.crossfader.to_bits(), Ordering::Relaxed);
        // A mix waiting for its deck to land is no mix yet.
        let mix = match self.fade {
            Some(Fade { began: Some((began, _)), ticks, .. }) => (self.clock.since(began) / ticks as f64).clamp(0.0, 1.0) as f32,
            _ => -1.0,
        };
        self.meter.mix.store(mix.to_bits(), Ordering::Relaxed);
        cued
    }
}

/// A crossfader position held to its travel, 0 (deck A) to 1 (deck B);
/// one that is not a number is at A.
#[must_use]
pub fn crossfader_position(x: f32) -> f32 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }
}

/// Deck A's share of the master at crossfader `x`: equal power, so the
/// two together keep the level through a mix — each 3 dB down at the
/// middle — and a deck alone at the far side is silent, as on any DJ
/// mixer. A sine of the distance to the far side rather than a cosine,
/// whose value at a right angle is not quite nothing in `f32`: silent
/// means silent.
#[must_use]
pub fn deck_a_gain(x: f32) -> f32 {
    deck_b_gain(1.0 - x.clamp(0.0, 1.0))
}

/// Deck B's share; see [`deck_a_gain`].
#[must_use]
pub fn deck_b_gain(x: f32) -> f32 {
    (x.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin()
}

/// Frames from the song's playhead to its next `quantum` — a beat, a bar,
/// or a bar whose number is a multiple of two or four — on its own map.
fn song_frames_to(song: SongAt, quantum: Quantum, rate: u32) -> u64 {
    let map = song.map;
    let at = song.position + i64::from(song.residual > 0);
    let target = match quantum {
        Quantum::None => return 0,
        Quantum::Beat => {
            let bar = map.bar_start(map.bar_at(at));
            let beat = map.signature_at(bar).beat_ticks().max(1);
            bar + (at - bar + beat - 1).div_euclid(beat) * beat
        }
        Quantum::Bar => map.bar_at_or_after(at),
        Quantum::TwoBars | Quantum::FourBars => {
            let every = if quantum == Quantum::TwoBars { 2 } else { 4 };
            let bar = map.bar_at(map.bar_at_or_after(at));
            map.bar_start(bar + (every - bar.rem_euclid(every)) % every)
        }
    };
    song.clock.frames_until(song.position, song.residual, target, rate)
}
