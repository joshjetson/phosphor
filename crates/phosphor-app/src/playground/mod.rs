//! The playground, the screen-free half: circles (slots) holding a loop — an
//! audio file or a song track's clip — two decks, a crossfader and a cue,
//! and what each of the player's moves asks of the engine.
//!
//! Everything here answers in [`MixerCommand`]s for the front end to send
//! (see [`crate::engine_build::Commands`]); the playing is the engine's
//! (`phosphor_core::mixer::playground`), and what it is doing comes back
//! through the shared [`PlaygroundMeter`].
//!
//! Launching, stopping, cueing and the crossfader are performance, never
//! undo steps — no DAW undoes a clip launch. Making and editing slots are,
//! and the screen that makes them records them.

pub mod add;
pub mod canvas;
pub mod chain;
pub mod decks;
pub mod downbeat;
pub mod edit;
pub mod fx;
pub mod fx_panel;
pub mod loader;
pub mod screen;
pub mod record;
pub mod session;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use phosphor_core::mixer::playground::{
    crossfader_position, LoopAudio, PlayerId, PlayerView, PlaygroundCommand, PlaygroundMeter, Quantum, Sound, Source,
    Views,
};
use phosphor_core::mixer::MixerCommand;
use phosphor_core::tempo_map::TempoMap;
use phosphor_core::transport::Transport;
use phosphor_plugin::sample::SamplePcm;

use crate::engine_build::Commands;
use crate::state::TrackState;
use crate::stretch::follow::{follow_loop, Asks, Follow};
use crate::stretch::renders::Table;
use crate::stretch::SyncMode;

/// What a slot plays.
#[derive(Debug, Clone)]
pub enum SlotSource {
    /// A WAV or MP3: its own tempo, and how many bars one time round is.
    /// `pcm` is `None` while it loads and when it was not found — a
    /// missing file keeps its slot, drawn in red, as a missing sample
    /// keeps its pad.
    File { path: PathBuf, bpm: f64, bars: u32, pcm: Option<Arc<SamplePcm>> },
    /// A song track's clip, looped by the track's own instrument — the
    /// track by its mixer id, so it survives the tracks being reordered;
    /// the clip by the tick it starts on, which is what names a clip on its
    /// track: a track's clips are kept in order of where they start, so
    /// their numbers move as clips are added before them, their starts
    /// do not.
    Track { track: usize, clip_start: i64 },
}

/// One circle.
#[derive(Debug, Clone)]
pub struct Slot {
    /// Who it is to the engine and the meter, for as long as the song is
    /// open: never reused, so a slot deleted while it plays cannot be
    /// mistaken for the one after it.
    pub id: u16,
    pub name: String,
    pub source: SlotSource,
    /// How a file follows the song's tempo. Every slot stays in time —
    /// a player reads its loop locked to the bar — so off plays as
    /// repitch does; beats (the default, as for any loaded loop) and
    /// smooth keep the pitch with a render.
    pub sync: SyncMode,
    /// Play once and stop at the end, rather than loop.
    pub once: bool,
    /// The render it plays for the song's tempo. Derived, never saved.
    pub follow: Option<Follow>,
    /// Where a file's first downbeat is, in seconds into it: what its loop
    /// starts from, so a recording with silence or a pickup ahead of beat
    /// one still lands beat one on the bar. Guessed when it is read; set
    /// by ear in grid mode. A song clip's is always nothing.
    pub downbeat: f64,
    /// The circle this one leads into in a chain, and how. See [`chain`].
    pub link: Option<chain::Link>,
    /// Where it stands on the canvas, once any circle has been moved —
    /// until then the grid lays them out in order. See [`canvas`].
    pub at: Option<canvas::Place>,
    /// Its own effects, the same slots a track's insert chain has: what
    /// every player plays it through. Empty for most. See [`fx`].
    pub fx: Vec<crate::state::FxInstance>,
}

/// What a player was last given, as this side knows it: `confirmed` once
/// the engine's meter has shown it, so a player the engine has emptied — a
/// loop played once that ended — is let go, and one just launched is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Given {
    slot: u16,
    confirmed: bool,
    /// For a track's clip, the number the engine was given for it — what
    /// is sent again when the clip's place in its track's list moves.
    clip: Option<usize>,
}

/// The playground as a song holds it.
#[derive(Debug, Clone)]
pub struct PlaygroundState {
    pub slots: Vec<Slot>,
    pub quantum: Quantum,
    /// 0 is all deck A, 1 all deck B.
    pub crossfader: f32,
    /// The decks' cue switches.
    pub cued: [bool; 2],
    /// How many bars an automatic mix takes. See [`decks`].
    pub mix_bars: u32,
    /// What each player — A, B, the cue's two — was last given.
    given: [Option<Given>; PlayerId::COUNT],
    next_id: u16,
    /// The engine's deck B is the one the screen calls A: deck A ran out
    /// and B took its place. See [`decks`].
    swapped: bool,
    /// The automatic mix under way.
    mix: Option<decks::AutoMix>,
    /// Deck A's circle, as a chain follows it. See [`chain`].
    run: chain::Run,
    /// The last placement a chain's next was given: each next's own.
    placements: u32,
    /// The link being rehearsed on the cue, by the circle it leaves.
    rehearsing: Option<chain::Rehearsing>,
    /// Every file that finished loading, by slot id: what an undo step
    /// taken while it loaded puts back. See [`edit`].
    landed: HashMap<u16, Landed>,
    /// What the engine says its players are doing.
    pub meter: Arc<PlaygroundMeter>,
    /// Files being read off the screen's thread.
    pub loader: loader::Loader,
}

/// A file as its load left it: its sound, what the reading guessed, and
/// whether it plays through once.
#[derive(Debug, Clone)]
struct Landed {
    pcm: Arc<SamplePcm>,
    guess: Option<(loader::Guess, bool)>,
}

impl Default for PlaygroundState {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            quantum: Quantum::default(),
            crossfader: 0.0,
            cued: [false; 2],
            mix_bars: decks::DEFAULT_MIX_BARS,
            given: [None; PlayerId::COUNT],
            next_id: 0,
            swapped: false,
            mix: None,
            run: chain::Run::default(),
            placements: 0,
            rehearsing: None,
            landed: HashMap::new(),
            meter: Arc::new(PlaygroundMeter::default()),
            loader: loader::Loader::default(),
        }
    }
}

/// The song, as a launch reads it: its tracks for a track slot's clip, its
/// map for its bar and tempo.
#[derive(Clone, Copy)]
pub struct Song<'a> {
    pub tracks: &'a [TrackState],
    pub tempo: &'a TempoMap,
}

impl<'a> Song<'a> {
    /// Quarter notes in the bar the playground counts in: the song's first.
    #[must_use]
    pub fn quarters_per_bar(self) -> f64 {
        self.tempo.signature_at(0).bar_ticks() as f64 / Transport::PPQ as f64
    }

    fn track(self, track: usize) -> Option<&'a TrackState> {
        self.tracks.iter().find(|t| t.mixer_id == Some(track))
    }

    /// The clip of `track` starting on `clip_start`, and its number in the
    /// track's list as the engine numbers it.
    fn clip(self, track: usize, clip_start: i64) -> Option<(usize, &'a crate::state::Clip)> {
        self.track(track)?.clips.iter().enumerate().find(|(_, c)| c.start_tick == clip_start)
    }
}

impl PlaygroundState {
    /// Whether there is anything to keep: what a session writes nothing
    /// for.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
            && self.quantum == Quantum::default()
            && self.crossfader == 0.0
            && self.mix_bars == decks::DEFAULT_MIX_BARS
    }

    fn take_id(&mut self) -> u16 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        id
    }

    /// The slot with engine id `id`.
    #[must_use]
    pub fn slot(&self, id: u16) -> Option<&Slot> {
        self.slots.iter().find(|s| s.id == id)
    }

    /// Whether slot `index`'s sound is missing — a file not found, or a
    /// track or clip gone from the song — to draw it in red.
    #[must_use]
    pub fn is_missing(&self, index: usize, song: Song) -> bool {
        self.slots.get(index).is_some_and(|slot| match &slot.source {
            SlotSource::File { pcm, .. } => pcm.is_none() && !self.loader.is_loading(slot.id),
            SlotSource::Track { track, clip_start } => song.clip(*track, *clip_start).is_none(),
        })
    }

    /// A slot for `source`, named `name`. Answers its index.
    fn add(&mut self, name: String, source: SlotSource) -> usize {
        let id = self.take_id();
        // On a canvas, beside the last circle until the screen says where.
        let at = self.pinned().then(|| self.spare(canvas::Grid::default(), self.slots.len()));
        let slot = Slot { id, name, source, sync: SyncMode::Beats, once: false, follow: None, downbeat: 0.0, link: None, at, fx: Vec::new() };
        self.slots.push(slot);
        self.slots.len() - 1
    }

    /// A slot for the audio file at `path`, read off the screen's thread
    /// (see [`loader`]): it is there at once, loading, and plays once its
    /// sound has landed — [`PlaygroundState::follow`] collects it. Answers
    /// its index.
    pub fn load_file(&mut self, path: PathBuf, song: Song) -> usize {
        let name = path.file_stem().map_or_else(|| "loop".into(), |s| s.to_string_lossy().into_owned());
        // The song's tempo and a bar until the file says its own.
        let index = self.add(name, SlotSource::File { path: path.clone(), bpm: song.tempo.base_bpm(), bars: 1, pcm: None });
        let id = self.slots[index].id;
        self.loader.start(id, path, Some((song.tempo.base_bpm(), song.quarters_per_bar())));
        index
    }

    /// A slot looping the clip starting on `clip_start` of the track with
    /// mixer id `track`, named `name`. Answers its index.
    pub fn add_track_slot(&mut self, track: usize, clip_start: i64, name: String) -> usize {
        self.add(name, SlotSource::Track { track, clip_start })
    }

    /// One time round slot `index`, in ticks — a file's bars, a clip's
    /// length — or `None` when the slot or its clip is gone.
    #[must_use]
    pub fn loop_ticks(&self, index: usize, song: Song) -> Option<i64> {
        let ticks = match &self.slots.get(index)?.source {
            SlotSource::File { bars, .. } => i64::from(*bars) * song.tempo.signature_at(0).bar_ticks(),
            SlotSource::Track { track, clip_start } => song.clip(*track, *clip_start)?.1.length_ticks,
        };
        Some(ticks.max(1))
    }

    /// The engine's source for slot `index`, or why it cannot play.
    fn source(&self, index: usize, song: Song) -> Result<Source, String> {
        let slot = self.slots.get(index).ok_or_else(|| "no such circle".to_string())?;
        let sound = match &slot.source {
            SlotSource::File { pcm: None, .. } if self.loader.is_loading(slot.id) => {
                return Err(format!("{} is still loading \u{b7} a moment", slot.name));
            }
            SlotSource::File { path, pcm: None, .. } => {
                return Err(format!("{} is missing \u{b7} {} was not found", slot.name, path.display()));
            }
            SlotSource::File { bpm, bars, pcm: Some(pcm), .. } => {
                Sound::Audio(loop_audio(pcm, slot.follow.as_ref(), (*bpm, *bars, slot.downbeat), song.quarters_per_bar()))
            }
            SlotSource::Track { track, clip_start } => {
                let Some((clip, _)) = song.clip(*track, *clip_start) else {
                    return Err(format!("{} is missing \u{b7} its track or clip is gone from the song", slot.name));
                };
                // Only an instrument plays a clip's notes: an audio track's
                // recordings and a frozen track's render play on the song's
                // own time.
                match song.track(*track) {
                    Some(t) if t.is_audio() => {
                        return Err(format!("{} is a recording \u{b7} load its file to loop it", slot.name));
                    }
                    Some(t) if t.frozen.is_some() => {
                        return Err(format!("{} is on a frozen track \u{b7} unfreeze it to loop its clip", slot.name));
                    }
                    _ => {}
                }
                Sound::Track { track_id: *track, clip_index: clip }
            }
        };
        let loop_ticks = self.loop_ticks(index, song).unwrap_or(1);
        Ok(Source { slot: slot.id, sound, loop_ticks, once: slot.once })
    }

    /// Launch slot `index` on the deck it belongs on: deck A when A is
    /// free, else B — or, with both busy, whichever the crossfader is not
    /// leaning to, so the deck on air is never cut. Answers the deck, or
    /// why the slot cannot play.
    pub fn launch(&mut self, index: usize, song: Song, out: &mut Commands) -> Result<PlayerId, String> {
        // A track already on a deck changes clip there, as a session
        // view's track plays one clip at a time.
        let track = self.slots.get(index).and_then(|s| self.track_of(s.id));
        let holding = [PlayerId::A, PlayerId::B]
            .into_iter()
            .find(|&p| track.is_some() && self.on(p).and_then(|slot| self.track_of(slot)) == track);
        let player = holding.unwrap_or(match (self.given[0].is_some(), self.given[1].is_some()) {
            (false, _) => PlayerId::A,
            (true, false) => PlayerId::B,
            (true, true) if self.crossfader > 0.5 => PlayerId::A,
            (true, true) => PlayerId::B,
        });
        self.launch_on(index, player, song, out)?;
        Ok(player)
    }

    /// Launch slot `index` on `player` from its next quantum — the
    /// preview at once, phase-aligned.
    pub fn launch_on(&mut self, index: usize, player: PlayerId, song: Song, out: &mut Commands) -> Result<(), String> {
        let source = self.source(index, song)?;
        self.track_free(index, player)?;
        self.cue_taken(player);
        self.give(player, &source);
        self.stage_fx(player, index, out);
        out.push(MixerCommand::Playground(PlaygroundCommand::Launch { player, source }));
        Ok(())
    }

    /// Whether circle `index` may play on `player`: a track plays on one
    /// player at a time — its strip has one place to go, and a preview of
    /// it would be the deck's sound in the cue with the deck's own notes
    /// cut under it. The engine refuses the same, without a word; this is
    /// where the words are.
    fn track_free(&self, index: usize, player: PlayerId) -> Result<(), String> {
        let Some(track) = self.slots.get(index).and_then(|s| self.track_of(s.id)) else { return Ok(()) };
        let elsewhere = PlayerId::ALL
            .into_iter()
            .filter(|&p| p != player)
            .find(|&p| self.on(p).and_then(|slot| self.track_of(slot)) == Some(track));
        match elsewhere {
            Some(other) => Err(format!("{} \u{b7} its track is on {} already", self.slots[index].name, player_words(other))),
            None => Ok(()),
        }
    }

    /// What `player` is told to play, as this side keeps it. A mix asked
    /// into it is over: the engine drops it as the player is told anew.
    fn give(&mut self, player: PlayerId, source: &Source) {
        self.drop_mix_into(player);
        let clip = match source.sound {
            Sound::Track { clip_index, .. } => Some(clip_index),
            Sound::Audio(_) => None,
        };
        self.given[player.index()] = Some(Given { slot: source.slot, confirmed: false, clip });
    }

    /// A launch, a stop or a cut of a cue player ends a rehearsal, as it
    /// does on the engine's side: the cue is wanted for something else.
    fn cue_taken(&mut self, player: PlayerId) {
        if player.cue_only() && self.rehearsing.take().is_some() {
            self.given[PlayerId::Next.index()] = None;
        }
    }

    /// Stop `player` at its next quantum (the preview at once).
    pub fn stop(&mut self, player: PlayerId, out: &mut Commands) {
        self.cue_taken(player);
        self.drop_mix_into(player);
        self.given[player.index()] = None;
        out.push(MixerCommand::Playground(PlaygroundCommand::Stop { player }));
    }

    /// Stop `player` now rather than at its quantum: what plays a circle
    /// that is gone. An automatic mix it was part of ends with it.
    pub fn cut(&mut self, player: PlayerId, out: &mut Commands) {
        self.cue_taken(player);
        self.given[player.index()] = None;
        if !player.cue_only() {
            self.mix = None;
        }
        out.push(MixerCommand::Playground(PlaygroundCommand::Cut { player }));
    }

    /// Everything off now: a song closing.
    pub fn stop_all(&mut self, out: &mut Commands) {
        self.given = [None; PlayerId::COUNT];
        self.rehearsing = None;
        out.push(MixerCommand::Playground(PlaygroundCommand::StopAll));
    }

    /// A song closing: everything off, and a playground of its own for the
    /// next — the meter the engine writes kept, the engine's settings back
    /// to their defaults. A playground never touched tells the engine
    /// nothing, so a song that never used it closes as it always did.
    pub fn clear(&mut self, out: &mut Commands) {
        let touched = !self.is_empty() || self.given.iter().any(Option::is_some) || self.cued.iter().any(|&c| c);
        *self = Self { meter: Arc::clone(&self.meter), ..Self::default() };
        if touched {
            out.push(MixerCommand::Playground(PlaygroundCommand::StopAll));
            self.settings(out);
        }
    }

    /// Listen to slot `index` on the cue alone, phase-aligned to what is
    /// playing — or, when it is already there, stop listening. Answers
    /// whether it is on the cue now.
    pub fn cue_slot(&mut self, index: usize, song: Song, out: &mut Commands) -> Result<bool, String> {
        let id = self.slots.get(index).map(|s| s.id);
        if id.is_some() && self.on(PlayerId::Preview) == id {
            self.stop(PlayerId::Preview, out);
            return Ok(false);
        }
        self.launch_on(index, PlayerId::Preview, song, out)?;
        Ok(true)
    }

    /// A deck's cue switch. The cue's own players are always on the cue.
    pub fn cue_deck(&mut self, player: PlayerId, on: bool, out: &mut Commands) {
        if !player.cue_only() {
            self.cued[player.index()] = on;
            out.push(MixerCommand::Playground(PlaygroundCommand::Cue { player, on }));
        }
    }

    /// The crossfader, 0 (deck A) to 1 (deck B).
    pub fn set_crossfader(&mut self, x: f32, out: &mut Commands) {
        self.crossfader = crossfader_position(x);
        out.push(MixerCommand::Playground(PlaygroundCommand::Crossfader(self.crossfader)));
    }

    pub fn set_quantum(&mut self, quantum: Quantum, out: &mut Commands) {
        self.quantum = quantum;
        out.push(MixerCommand::Playground(PlaygroundCommand::Quantum(quantum)));
    }

    /// The settings the engine keeps, all at once: what a song opened is
    /// told.
    pub fn settings(&self, out: &mut Commands) {
        out.push(MixerCommand::Playground(PlaygroundCommand::Quantum(self.quantum)));
        out.push(MixerCommand::Playground(PlaygroundCommand::Crossfader(self.crossfader)));
        for player in [PlayerId::A, PlayerId::B] {
            out.push(MixerCommand::Playground(PlaygroundCommand::Cue { player, on: self.cued[player.index()] }));
        }
    }

    /// The slot on `player`, as this side knows it.
    #[must_use]
    pub fn on(&self, player: PlayerId) -> Option<u16> {
        self.given[player.index()].map(|g| g.slot)
    }

    /// The track slot `id` plays, if it is a track's.
    fn track_of(&self, id: u16) -> Option<usize> {
        match self.slot(id)?.source {
            SlotSource::Track { track, .. } => Some(track),
            SlotSource::File { .. } => None,
        }
    }

    /// Once a frame: files that finished loading into their slots, every
    /// file slot onto the render for the song's tempo (asking for missing
    /// ones), the players holding a slot whose sound changed told, and the
    /// players the engine has emptied let go. Answers what the player
    /// should be told — a file that would not load.
    pub fn follow(&mut self, song: Song, table: &dyn Table, asks: &mut Asks, out: &mut Commands) -> Vec<String> {
        let mut said = self.collect_loads();
        self.follow_tracks(song, out, &mut said);
        let views = self.meter.views();
        let song_bpm = song.tempo.base_bpm();
        for index in 0..self.slots.len() {
            let slot = &mut self.slots[index];
            let SlotSource::File { bpm, pcm: Some(pcm), .. } = &slot.source else { continue };
            let pcm = Arc::clone(pcm);
            if follow_loop(&mut slot.follow, &pcm, (slot.sync, *bpm), song_bpm, table, asks) {
                self.refresh_holders(index, &views, song, out);
            }
        }
        for (given, view) in self.given.iter_mut().zip(&views) {
            let Some(g) = given.as_mut() else { continue };
            if view.slot == Some(g.slot) || view.queued == Some(Some(g.slot)) {
                g.confirmed = true;
            } else if g.confirmed && view.slot.is_none() && view.queued.is_none() {
                *given = None;
            }
        }
        said
    }

    /// Circle `index`'s sound changed — a render landed, its downbeat
    /// moved: every player holding it, or about to, carries on in phase on
    /// the new one.
    fn refresh_holders(&self, index: usize, views: &Views, song: Song, out: &mut Commands) {
        let Some(id) = self.slots.get(index).map(|s| s.id) else { return };
        let held = |v: &PlayerView| v.slot == Some(id) || v.queued == Some(Some(id));
        let playing = views.iter().any(held) || self.given.iter().flatten().any(|g| g.slot == id);
        if let (true, Ok(source)) = (playing, self.source(index, song)) {
            out.push(MixerCommand::Playground(PlaygroundCommand::Refresh { slot: id, sound: source.sound }));
        }
    }

    /// Put circle `index`'s downbeat at `seconds`, held inside its
    /// recording, and let whatever plays it hear the move at once.
    /// Answers where it landed; nothing for a song clip.
    pub fn set_downbeat(&mut self, index: usize, seconds: f64, song: Song, out: &mut Commands) -> Option<f64> {
        let slot = self.slots.get_mut(index)?;
        let SlotSource::File { pcm, .. } = &slot.source else { return None };
        slot.downbeat = downbeat::held(pcm.as_deref(), seconds);
        let at = slot.downbeat;
        self.refresh_holders(index, &self.meter.views(), song, out);
        Some(at)
    }

    /// The players holding a track's clip, kept on it as the song changes
    /// under them: a clip whose number moved (one added before it) is
    /// followed there; one deleted, or a track frozen, made a recording
    /// or deleted, stops its player and says why. Three players, a lookup
    /// each.
    fn follow_tracks(&mut self, song: Song, out: &mut Commands, said: &mut Vec<String>) {
        for player in PlayerId::ALL {
            let Some(given) = self.given[player.index()] else { continue };
            let Some(index) = self.slots.iter().position(|s| s.id == given.slot) else { continue };
            if !matches!(self.slots[index].source, SlotSource::Track { .. }) {
                continue;
            }
            match self.source(index, song) {
                Ok(source) => {
                    let Sound::Track { clip_index, .. } = source.sound else { continue };
                    if given.clip != Some(clip_index) {
                        self.given[player.index()] = Some(Given { clip: Some(clip_index), ..given });
                        out.push(MixerCommand::Playground(PlaygroundCommand::Refresh { slot: given.slot, sound: source.sound }));
                    }
                }
                Err(why) => {
                    self.stop(player, out);
                    said.push(format!("{} stopped \u{b7} {why}", player_words(player)));
                }
            }
        }
    }

    /// Files whose reading finished, into their slots: their sound, and
    /// the tempo and bars the reading guessed. Answers what would not
    /// load, in words.
    fn collect_loads(&mut self) -> Vec<String> {
        let mut said = Vec::new();
        for (id, loaded) in self.loader.poll() {
            let read = match loaded {
                Ok(read) => read,
                Err(why) => {
                    if let Some(slot) = self.slot(id) {
                        said.push(format!("{} could not be read \u{b7} {why}", slot.name));
                    }
                    continue;
                }
            };
            let guess = read.guess.map(|g| (g, plays_through(&read.pcm, g.bars)));
            let landed = Landed { pcm: read.pcm, guess };
            if let Some(slot) = self.slots.iter_mut().find(|s| s.id == id) {
                landed.fill(slot);
            }
            // Kept for an undo step taken while it loaded, whose slot comes
            // back without it — the slot may be gone now and back later.
            self.landed.insert(id, landed);
        }
        said
    }
}

impl Landed {
    /// Put the load into `slot`: its sound, and what the reading guessed.
    fn fill(&self, slot: &mut Slot) {
        let SlotSource::File { bpm, bars, pcm, .. } = &mut slot.source else { return };
        *pcm = Some(Arc::clone(&self.pcm));
        if let Some((guess, through)) = self.guess {
            (*bpm, *bars) = (guess.bpm, guess.bars);
            slot.downbeat = guess.downbeat;
            slot.once = through;
        }
    }
}

/// A file longer than this many bars, or [`SONG_SECONDS`], is a whole song
/// rather than a loop: it plays through once, and the deck after it takes
/// over when it ends, as a DJ's next track does.
const SONG_BARS: u32 = 32;
const SONG_SECONDS: f64 = 60.0;

/// Whether a file `bars` long plays through once rather than looping.
fn plays_through(pcm: &SamplePcm, bars: u32) -> bool {
    let seconds = pcm.frames() as f64 / f64::from(pcm.sample_rate.max(1.0));
    bars > SONG_BARS || seconds > SONG_SECONDS
}

/// A player in a sentence.
fn player_words(player: PlayerId) -> &'static str {
    match player {
        PlayerId::A => "deck A",
        PlayerId::B => "deck B",
        PlayerId::Preview | PlayerId::Next => "the cue",
    }
}

/// A file's loop as a player reads it: the render for the song's tempo
/// when it has one, else the recording; and where in that buffer it
/// starts — its downbeat, `downbeat` seconds into the recording — and how
/// many of its frames one time round covers — `bars` bars at the tempo it
/// was made at — both moved onto the render by the render's own line.
fn loop_audio(pcm: &Arc<SamplePcm>, follow: Option<&Follow>, (bpm, bars, downbeat): (f64, u32, f64), quarters_per_bar: f64) -> LoopAudio {
    let rate = f64::from(pcm.sample_rate);
    let seconds = f64::from(bars) * quarters_per_bar * 60.0 / bpm.max(f64::MIN_POSITIVE);
    let (first, frames) = (downbeat.max(0.0) * rate, seconds * rate);
    match follow.filter(|f| f.is_of(pcm) && f.key.is_some()) {
        Some(render) => {
            let start = render.warp.output_at(first);
            LoopAudio { pcm: Arc::clone(&render.pcm), start, frames: render.warp.output_at(first + frames) - start }
        }
        None => LoopAudio { pcm: Arc::clone(pcm), start: first, frames },
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod screen_tests;
#[cfg(test)]
mod canvas_tests;
