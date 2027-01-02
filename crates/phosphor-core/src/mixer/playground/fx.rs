//! A circle's own effects, on the players that play it.
//!
//! A circle owns an insert chain — the very chain a track has, six slots —
//! and a player plays the circle through a chain of its own, built from the
//! circle's on the screen's thread and handed over with the launch. So two
//! players holding one circle — deck A, and the cue's preview of it — each
//! run their own delay lines, and one's tail never bleeds into the other;
//! they share their settings, because every edit of the circle reaches all
//! of them.
//!
//! # Which chain is whose
//!
//! A player holds a circle's chain in one of two places: `on`, the chain
//! the sound it plays runs through, and `next`, the one the launch waiting
//! for its quantum brings. A chain is *staged* ([`LoopFx::Stage`]) just
//! before the launch it is for, and that launch takes it; the mixer drops a
//! staged chain at the first command after it that is not another stage,
//! so a chain never waits for a launch that did not come.
//!
//! The screen edits a circle's chains by the circle: a knob or a bypass
//! reaches every player holding it, in place; a change of shape — an
//! effect added, taken out or moved, an undo — brings a fresh chain for
//! each holder, at that holder's place in [`Holders`].
//!
//! # Tails
//!
//! A delay or a reverb sounds on after what feeds it stops, as a DJ's deck
//! effects do. A chain whose sound has stopped runs on, on silence, until
//! it has been quiet for [`REST_SECONDS`]; one let go of — a switch to
//! another circle, a new shape — rings out beside the chain that takes
//! over, as the player's *tail*; and a tail pushed aside by another fades
//! out over one block rather than stopping dead. All of it is in the
//! player's own buffer, so the deck's crossfader share carries the tails as
//! it carries the loop.
//!
//! # Real time
//!
//! Nothing here allocates or frees: a chain arrives built, and every chain
//! let go of goes back down the retire channel (see [`Retired`]).

use crossbeam_channel::Sender;

use crate::fx::tap::FxTap;
use crate::fx::{FxChain, FxContext, FxScratch};

use super::super::{retire_to, Retired};
use super::{PlayerId, Playground, Stereo};

/// How many chains of one circle there can be at once: a chain playing and
/// a chain waiting, on each player.
pub const HOLDERS: usize = 2 * PlayerId::COUNT;

/// A fresh chain for each holder of a circle, by [`holder`]; none where
/// the screen saw no holder.
pub type Holders = [Option<FxChain>; HOLDERS];

/// Where `player`'s chain — the one playing, or with `waiting` the one its
/// waiting launch brings — sits in [`Holders`].
#[must_use]
pub const fn holder(player: PlayerId, waiting: bool) -> usize {
    player.index() * 2 + waiting as usize
}

/// What the screen asks of the circles' chains. Carried by
/// [`super::super::MixerCommand::LoopFx`].
// The fresh chains travel by value, as a pattern's block does (see
// `protocol`): boxed, they would be a free on the audio thread; and every
// command is as wide as a pattern's anyway.
#[allow(clippy::large_enum_variant)]
pub enum LoopFx {
    /// The chain the next launch on `player` plays circle `slot` through,
    /// sent just before that launch.
    Stage { player: PlayerId, slot: u16, chain: FxChain },
    /// Circle `slot`'s chain changed shape: each player holding it takes
    /// the fresh chain at its place in `chains`, the one it had ringing
    /// out; a holder with none there plays the circle dry from now.
    Replace { slot: u16, chains: Holders },
    /// One knob of one effect of circle `slot`, on every chain of it.
    Param { slot: u16, fx: usize, param: usize, value: f32 },
    /// One effect's bypass switch, on every chain of circle `slot`.
    Bypass { slot: u16, fx: usize, bypass: bool },
}

/// A sample below this is silence to a chain's tail: −80 dB.
const QUIET: f32 = 1e-4;
/// How long a tail is quiet before it is done: long enough for the gap
/// between a slow delay's repeats.
pub(super) const REST_SECONDS: f64 = 3.0;
/// The longest a tail rings, however loud: a delay fed back for ever is
/// let go of in the end.
const RING_SECONDS: f64 = 30.0;

/// A circle's chain, by the circle.
struct Tagged {
    slot: u16,
    chain: FxChain,
}

/// How long a chain has rung with nothing feeding it.
#[derive(Clone, Copy, Default)]
struct Rest {
    quiet: usize,
    rung: usize,
    done: bool,
}

/// A chain let go of, ringing out on silence.
struct Tail {
    chain: FxChain,
    rest: Rest,
}

/// One player's chains.
pub(super) struct PlayerFx {
    on: Option<Tagged>,
    /// How long `on` has rung since its sound stopped.
    on_rest: Rest,
    next: Option<Tagged>,
    staged: Option<Tagged>,
    tail: Option<Tail>,
    /// Tails pushed aside this block, fading out over it: room for every
    /// chain one block can let go of — a stop-all's two, and a tail a
    /// switch pushed aside before it.
    fading: [Option<FxChain>; 3],
    /// A tail's sound, worked out beside the player's own.
    tail_l: Vec<f32>,
    tail_r: Vec<f32>,
    /// The dry copy a bypass crossfade needs, the player's own as a
    /// track's is.
    scratch: FxScratch,
    /// [`REST_SECONDS`] and [`RING_SECONDS`] in frames.
    limits: (usize, usize),
    retire: Option<Sender<Retired>>,
}

impl PlayerFx {
    pub(super) fn new(max_frames: usize, sample_rate: u32) -> Self {
        let frames = |seconds: f64| (seconds * f64::from(sample_rate)) as usize;
        Self {
            on: None,
            on_rest: Rest::default(),
            next: None,
            staged: None,
            tail: None,
            fading: [None, None, None],
            tail_l: vec![0.0; max_frames],
            tail_r: vec![0.0; max_frames],
            scratch: FxScratch::new(max_frames),
            limits: (frames(REST_SECONDS), frames(RING_SECONDS)),
            retire: None,
        }
    }

    fn retire(&self, chain: FxChain) {
        retire_to(self.retire.as_ref(), Retired::Chain(chain));
    }

    fn retire_tagged(&self, tagged: Option<Tagged>) {
        if let Some(t) = tagged {
            self.retire(t.chain);
        }
    }

    /// The chain the next launch is to take.
    fn stage(&mut self, slot: u16, chain: FxChain) {
        let old = self.staged.replace(Tagged { slot, chain });
        self.retire_tagged(old);
    }

    /// A staged chain no launch took.
    fn unstage(&mut self) {
        let old = self.staged.take();
        self.retire_tagged(old);
    }

    /// The player told to wait for circle `slot` — or, with `None`, for a
    /// stop, or for nothing: the waiting launch's chain is the one staged
    /// for it, and any it replaces goes.
    pub(super) fn queued(&mut self, slot: Option<u16>) {
        let staged = self.staged.take();
        let (taken, refused) = match staged {
            Some(t) if Some(t.slot) == slot => (Some(t), None),
            other => (None, other),
        };
        self.retire_tagged(refused);
        let old = std::mem::replace(&mut self.next, taken);
        self.retire_tagged(old);
    }

    /// The waiting launch let go of without a word — a cut, a rehearsal
    /// ended — its chain with it. A chain staged for the command after
    /// stays staged for it.
    pub(super) fn unwait(&mut self) {
        let old = self.next.take();
        self.retire_tagged(old);
    }

    /// Whether a chain is sounding with nothing played into it: a tail, or
    /// the chain of a sound that stopped, still ringing.
    pub(super) fn rings(&self) -> bool {
        self.on.as_ref().is_some_and(|o| !o.chain.is_empty())
            || self.tail.is_some()
            || self.fading.iter().any(Option::is_some)
    }

    /// A panic: every tail dropped now, the chain playing kept at rest, and
    /// the waiting one gone with the launch it waited with.
    pub(super) fn reset(&mut self) {
        if let Some(on) = self.on.as_mut() {
            on.chain.reset();
        }
        self.unwait();
        self.on_rest = Rest::default();
        if let Some(tail) = self.tail.take() {
            self.retire(tail.chain);
        }
        for fading in &mut self.fading {
            if let Some(chain) = fading.take() {
                retire_to(self.retire.as_ref(), Retired::Chain(chain));
            }
        }
    }

    /// Everything off with the song closing: the chains faded out over
    /// the next block rather than left to ring into the next song.
    pub(super) fn let_go(&mut self) {
        if let Some(on) = self.on.take() {
            self.push_fading(on.chain);
        }
        if let Some(tail) = self.tail.take() {
            self.push_fading(tail.chain);
        }
    }

    fn push_fading(&mut self, chain: FxChain) {
        match self.fading.iter_mut().find(|f| f.is_none()) {
            Some(free) => *free = Some(chain),
            None => self.retire(chain),
        }
    }

    /// `chain` let go of: it rings out as the tail, the one before it
    /// faded out.
    fn ring_out(&mut self, chain: FxChain) {
        if let Some(old) = self.tail.replace(Tail { chain, rest: Rest::default() }) {
            self.push_fading(old.chain);
        }
    }

    /// Circle `slot`'s fresh chains, this player's taken from `chains`.
    fn replace(&mut self, slot: u16, player: PlayerId, chains: &mut Holders) {
        if self.on.as_ref().is_some_and(|t| t.slot == slot) {
            let fresh = chains[holder(player, false)].take().map(|chain| Tagged { slot, chain });
            if let Some(old) = std::mem::replace(&mut self.on, fresh) {
                self.ring_out(old.chain);
            }
            self.on_rest = Rest::default();
        }
        if self.next.as_ref().is_some_and(|t| t.slot == slot) {
            let fresh = chains[holder(player, true)].take().map(|chain| Tagged { slot, chain });
            let old = std::mem::replace(&mut self.next, fresh);
            self.retire_tagged(old);
        }
    }

    /// Whether the chain it plays through now is circle `slot`'s.
    pub(super) fn plays(&self, slot: u16) -> bool {
        self.on.as_ref().is_some_and(|t| t.slot == slot)
    }

    /// Every chain of circle `slot` this player holds.
    fn chains_of(&mut self, slot: u16) -> impl Iterator<Item = &mut FxChain> {
        [self.on.as_mut(), self.next.as_mut()].into_iter().flatten().filter(move |t| t.slot == slot).map(|t| &mut t.chain)
    }

    /// The block through the chains: `switch`, when the player's sound
    /// changed this block, is the frame it did and the circle it plays
    /// from there (none for a stop); `sounding`, whether anything plays
    /// into the chain at all. Constant work a frame for each chain run.
    pub(super) fn run(
        &mut self,
        (l, r): Stereo,
        switch: Option<(usize, Option<u16>)>,
        (sounding, tap): (bool, &mut Option<Box<FxTap>>),
        ctx: &FxContext,
    ) {
        let frames = l.len().min(r.len());
        // A driver past its own stated maximum, as for every buffer in the
        // mixer: one allocation is a glitch, the alternative a panic.
        if self.tail_l.len() < frames {
            self.tail_l.resize(frames, 0.0);
            self.tail_r.resize(frames, 0.0);
        }
        let (mut from, mut tail_from) = (0, 0);
        if let Some((k, Some(slot))) = switch {
            let k = k.min(frames);
            // The chain the new sound brought takes over at its first
            // frame; the one it leaves plays the frames before and rings
            // out from there.
            let incoming = match self.next.take() {
                Some(t) if t.slot == slot => Some(t),
                other => {
                    self.retire_tagged(other);
                    None
                }
            };
            if let Some(mut out) = self.on.take() {
                out.chain.process(&mut l[..k], &mut r[..k], ctx, &mut self.scratch);
                self.ring_out(out.chain);
                tail_from = k;
            }
            self.on = incoming;
            self.on_rest = Rest::default();
            from = k;
        }
        let limits = self.limits;
        if let Some(on) = self.on.as_mut() {
            // The tap, when it is this circle's, in the chain while it runs.
            let scratch = &mut self.scratch;
            on.chain.lend_tap(tap, |chain| chain.process(&mut l[from..frames], &mut r[from..frames], ctx, scratch));
            if sounding {
                self.on_rest = Rest::default();
            } else {
                self.on_rest.note(peak(&l[..frames], &r[..frames]), frames, limits);
            }
        }
        // A chain whose sound stopped, quiet long enough: done with.
        if self.on_rest.done {
            self.on_rest = Rest::default();
            let rested = self.on.take();
            self.retire_tagged(rested);
        }
        // What is being let go of, on silence, added in: faded out over
        // the block when pushed aside, else ringing on.
        for index in 0..self.fading.len() {
            let Some(mut chain) = self.fading[index].take() else { continue };
            let (tl, tr) = (&mut self.tail_l[..frames], &mut self.tail_r[..frames]);
            tl.fill(0.0);
            tr.fill(0.0);
            chain.process(tl, tr, ctx, &mut self.scratch);
            let per = 1.0 / frames.max(1) as f32;
            for i in 0..frames {
                let g = 1.0 - (i + 1) as f32 * per;
                l[i] += tl[i] * g;
                r[i] += tr[i] * g;
            }
            self.retire(chain);
        }
        if let Some(tail) = self.tail.as_mut() {
            let (tl, tr) = (&mut self.tail_l[tail_from..frames], &mut self.tail_r[tail_from..frames]);
            tl.fill(0.0);
            tr.fill(0.0);
            tail.chain.process(tl, tr, ctx, &mut self.scratch);
            for (i, (a, b)) in tl.iter().zip(tr.iter()).enumerate() {
                l[tail_from + i] += a;
                r[tail_from + i] += b;
            }
            tail.rest.note(peak(tl, tr), frames - tail_from, limits);
            if tail.rest.done {
                let done = self.tail.take().expect("ringing");
                self.retire(done.chain);
            }
        }
    }
}

impl Rest {
    /// `frames` more rung, the loudest of them `peak`.
    fn note(&mut self, peak: f32, frames: usize, (rest_after, ring_for): (usize, usize)) {
        self.rung += frames;
        self.quiet = if peak < QUIET { self.quiet + frames } else { 0 };
        self.done = self.quiet >= rest_after || self.rung >= ring_for;
    }
}

/// The loudest sample of a block, either side.
fn peak(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r).fold(0.0f32, |m, s| m.max(s.abs()))
}

impl Playground {
    /// What the screen asks of the circles' chains.
    pub(crate) fn apply_fx(&mut self, command: LoopFx) {
        match command {
            LoopFx::Stage { player, slot, chain } => self.players[player.index()].fx.stage(slot, chain),
            LoopFx::Replace { slot, mut chains } => {
                for player in PlayerId::ALL {
                    self.players[player.index()].fx.replace(slot, player, &mut chains);
                }
                // Fresh chains for holders that were not there after all.
                let fx = &self.players[0].fx;
                for chain in chains.into_iter().flatten() {
                    fx.retire(chain);
                }
            }
            LoopFx::Param { slot, fx, param, value } => {
                for player in &mut self.players {
                    for chain in player.fx.chains_of(slot) {
                        chain.set_parameter(fx, param, value);
                    }
                }
            }
            LoopFx::Bypass { slot, fx, bypass } => {
                for player in &mut self.players {
                    for chain in player.fx.chains_of(slot) {
                        chain.set_bypass(fx, bypass);
                    }
                }
            }
        }
    }

    /// A chain staged for a launch that did not come next.
    pub(crate) fn unstage(&mut self) {
        for player in &mut self.players {
            player.fx.unstage();
        }
    }

    /// Where the players' chains go when they are let go of.
    pub(crate) fn retire_into(&mut self, to: &Sender<Retired>) {
        for player in &mut self.players {
            player.fx.retire = Some(to.clone());
        }
    }

    /// Each sounding player's block through its circle's chain, before the
    /// decks reach the crossfader and the cue.
    pub(crate) fn run_fx(&mut self, frames: usize, ctx: &FxContext) {
        // The tap goes to the first player playing its circle, and to no
        // other: one writer, whoever else plays the same circle.
        let circle = self.tap_circle;
        let holder = self.tap.as_ref().and_then(|_| self.players.iter().position(|p| p.fx.plays(circle)));
        for (at, player) in self.players.iter_mut().enumerate() {
            let tap = if holder == Some(at) { &mut self.tap } else { &mut None };
            player.run_fx(frames, ctx, tap);
        }
    }

    /// The effect tap moved onto circle `circle`, or taken away; answers
    /// the one it replaces, for the mixer to send home.
    pub(crate) fn set_tap(&mut self, tap: Option<(u16, Box<FxTap>)>) -> Option<Box<FxTap>> {
        let (circle, tap) = tap.map_or((self.tap_circle, None), |(circle, tap)| (circle, Some(tap)));
        self.tap_circle = circle;
        std::mem::replace(&mut self.tap, tap)
    }
}
