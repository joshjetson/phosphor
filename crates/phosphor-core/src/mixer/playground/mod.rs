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
mod player;
#[cfg(test)]
mod tests;

use clock::{Mark, Now};
use player::Player;

/// Which of the three players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerId {
    A,
    B,
    /// Heard on the cue only, never on the master: a slot listened to
    /// before it goes on a deck.
    Preview,
}

impl PlayerId {
    pub const ALL: [PlayerId; 3] = [PlayerId::A, PlayerId::B, PlayerId::Preview];

    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::A => 0,
            Self::B => 1,
            Self::Preview => 2,
        }
    }
}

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
}

/// A player as the screen sees it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlayerView {
    pub slot: Option<u16>,
    /// Waiting for its quantum: a slot, or a stop (`Some(None)`).
    pub queued: Option<Option<u16>>,
    /// Where the playing loop is, 0..1: the ring that drains.
    pub phase: f32,
}

/// What the audio thread says about the players, read by the screen. Three
/// atomics a player, written once a block.
#[derive(Debug, Default)]
pub struct PlaygroundMeter {
    players: [MeterSlot; 3],
}

#[derive(Debug, Default)]
struct MeterSlot {
    /// The slot playing, plus one; zero for none.
    slot: AtomicU32,
    /// The slot waiting, plus two; one for a stop waiting; zero for none.
    queued: AtomicU32,
    phase: AtomicU32,
}

impl PlaygroundMeter {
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
        }
    }

    fn publish(&self, player: usize, slot: Option<u16>, queued: Option<Option<u16>>, phase: f32) {
        let m = &self.players[player];
        m.slot.store(slot.map_or(0, |s| u32::from(s) + 1), Ordering::Relaxed);
        m.queued.store(
            match queued {
                None => 0,
                Some(None) => 1,
                Some(Some(s)) => u32::from(s) + 2,
            },
            Ordering::Relaxed,
        );
        m.phase.store(phase.to_bits(), Ordering::Relaxed);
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

pub struct Playground {
    players: [Player; 3],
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
            players: std::array::from_fn(|_| Player::new(max_frames, (FADE_MS * 1e-3 * f64::from(sample_rate)).max(1.0))),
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
                // One track, one player: its strip can only sum into one
                // buffer. The screen refuses with words; this is the guard.
                let taken = match source.sound {
                    Sound::Track { track_id, .. } => self
                        .players
                        .iter()
                        .enumerate()
                        .any(|(i, p)| i != player.index() && p.claims_track(track_id)),
                    Sound::Audio(_) => false,
                };
                if !taken {
                    self.players[player.index()].queue(Some(source));
                }
            }
            PlaygroundCommand::Stop { player } => self.players[player.index()].queue(None),
            PlaygroundCommand::Cut { player } => self.players[player.index()].stop_now(),
            PlaygroundCommand::Refresh { slot, sound } => {
                for player in &mut self.players {
                    player.refresh(slot, &sound);
                }
            }
            PlaygroundCommand::Crossfader(x) => self.crossfader = crossfader_position(x),
            PlaygroundCommand::Cue { player, on } => self.players[player.index()].cued = on,
            PlaygroundCommand::Quantum(q) => self.quantum = q,
            PlaygroundCommand::StopAll => {
                for player in &mut self.players {
                    player.stop_now();
                }
            }
        }
    }

    /// A panic: every player silent at once, nothing waiting.
    pub(crate) fn reset(&mut self) {
        for player in &mut self.players {
            player.reset();
        }
    }

    /// Start a block: settle what starts and stops in it, and clear the
    /// players' buffers for what plays.
    pub(crate) fn begin_block(&mut self, block: &Block) {
        self.clock.centibpm = block.centibpm;
        self.clock.rate = block.sample_rate;
        if !self.active() && !self.players.iter().any(Player::waiting) {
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
        }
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
            for (index, player) in self.players.iter().enumerate() {
                if !player.sounded() || !(player.cued || index == PlayerId::Preview.index()) {
                    continue;
                }
                if !cued {
                    cue_l[..frames].fill(0.0);
                    cue_r[..frames].fill(0.0);
                    cued = true;
                }
                for i in 0..frames {
                    cue_l[i] += player.buf_l[i];
                    cue_r[i] += player.buf_r[i];
                }
            }
        }
        self.crossfader_was = self.crossfader;
        self.clock.mark = self.clock.after(frames as u64);
        for (index, player) in self.players.iter_mut().enumerate() {
            player.end_block();
            // The meter is written every block, idle or not, so the
            // screen never reads a deck that has stopped as playing.
            let (slot, queued, phase) = player.view(self.clock);
            self.meter.publish(index, slot, queued, phase);
        }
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
