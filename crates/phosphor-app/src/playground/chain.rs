//! Chains: circles linked in order, so a set plays itself — each one, when
//! its time is nearly up, brings the next in on the free deck and mixes
//! into it, and deck B becomes A as it does after any mix.
//!
//! A link belongs to the circle it leaves: one link out of a circle, so
//! several chains stand side by side, and a link back to the start makes
//! a set that goes round. Each link says how its transition goes — how
//! long a loop plays before it (a loop goes round, so it is told how many
//! times; a file played once plays to its end), how many bars before that
//! end the next comes in, and how long the mix is.
//!
//! A link can be rehearsed on the cue while the room hears something else:
//! the loop it leaves and the one it goes into, at the transition's real
//! timing, mixed by the decks' own law in the headphones alone. It goes
//! round until it is stopped, and an edit to the link is heard on the next
//! time through.

use std::collections::HashMap;

use phosphor_core::mixer::playground::{PlayerId, PlaygroundCommand};
use phosphor_core::mixer::MixerCommand;

use super::decks::{Deck, MIX_BARS};
use super::{PlaygroundState, Song};
use crate::engine_build::Commands;

/// How a link's transition goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    /// The circle it leads into, by id.
    pub to: u16,
    /// Bars before the end of the one playing that the next comes in and
    /// the mix starts.
    pub start: u32,
    /// Bars the mix takes, one of [`MIX_BARS`].
    pub mix: u32,
    /// Times a loop goes round before its end; a file played once plays
    /// to its own.
    pub plays: u32,
}

impl Link {
    /// A link with its start and plays held to their ranges — what a
    /// session's numbers become.
    #[must_use]
    pub fn held(to: u16, start: u32, mix: u32, plays: u32) -> Self {
        Self { to, start: start.min(MOST), mix, plays: plays.clamp(1, MOST) }
    }
}

/// A new link's transition: four times round a loop, the next coming in
/// four bars from the end, an eight-bar mix — so a two-bar loop is heard
/// alone for half its time before the next joins it.
pub const DEFAULT_START: u32 = 4;
pub const DEFAULT_PLAYS: u32 = 4;
/// The most a link's start and plays go to.
const MOST: u32 = 64;

/// The part of a link a key changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Start,
    Mix,
    Plays,
}

/// Deck A's circle as a chain follows it: the next placed for it — the
/// link as it was sent, and the circle it leads into — and whether a busy
/// deck B has been said.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Run {
    on: Option<u16>,
    placed: Option<(Link, u16)>,
    /// The engine's name for the next placed, kept as it is placed again.
    placement: u32,
    waited: bool,
}

/// A rehearsal going round on the cue: the circle it leaves, and whether
/// the engine has been heard playing it yet.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rehearsing {
    from: u16,
    heard: bool,
}

/// Bars of the loop it leaves heard before a rehearsed transition, and of
/// the one it goes into after.
const LEAD_BARS: i64 = 2;
const TAIL_BARS: i64 = 2;

impl PlaygroundState {
    /// Link circle `from` into circle `to`, keeping the transition of a
    /// link it replaces. Answers the circle it led to before, if another.
    pub fn link(&mut self, from: usize, to: usize) -> Result<Option<u16>, String> {
        let to_id = self.slots.get(to).ok_or_else(|| "no circle there".to_string())?.id;
        let slot = self.slots.get_mut(from).ok_or_else(|| "no circle here".to_string())?;
        if slot.id == to_id {
            return Err("a circle cannot lead into itself".into());
        }
        let was = slot.link;
        slot.link = Some(match was {
            Some(link) => Link { to: to_id, ..link },
            None => Link { to: to_id, start: DEFAULT_START, mix: super::decks::DEFAULT_MIX_BARS, plays: DEFAULT_PLAYS },
        });
        Ok(was.map(|l| l.to).filter(|&t| t != to_id))
    }

    /// Take circle `index`'s link away. Answers it.
    pub fn unlink(&mut self, index: usize) -> Option<Link> {
        self.slots.get_mut(index)?.link.take()
    }

    /// The circle circle `index` leads into, by its place, when it is
    /// still there.
    #[must_use]
    pub fn linked_to(&self, index: usize) -> Option<usize> {
        self.index_of(self.slots.get(index)?.link?.to)
    }

    /// One part of circle `index`'s link moved `steps` along: the start
    /// and the plays a bar or a time at a step, the mix along
    /// [`MIX_BARS`]. Answers the link as it is now.
    pub fn step_link(&mut self, index: usize, part: Part, steps: i32) -> Option<Link> {
        let link = self.slots.get_mut(index)?.link.as_mut()?;
        let step = |v: u32, min: u32| (i64::from(v) + i64::from(steps)).clamp(i64::from(min), i64::from(MOST)) as u32;
        match part {
            Part::Start => link.start = step(link.start, 0),
            Part::Plays => link.plays = step(link.plays, 1),
            Part::Mix => {
                let at = MIX_BARS.iter().position(|&b| b == link.mix).unwrap_or(3) as i32;
                link.mix = MIX_BARS[(at + steps).clamp(0, MIX_BARS.len() as i32 - 1) as usize];
            }
        }
        Some(*link)
    }

    /// Where every circle stands in a chain, by its place: the chain's
    /// number and the circle's in it, from one — nothing for a circle no
    /// link touches. Chains are numbered in the grid's order of their first
    /// circles; a chain that goes round starts at its earliest. One pass
    /// over the circles and their links, through a map of ids.
    #[must_use]
    pub fn chain_marks(&self) -> Vec<Option<(usize, usize)>> {
        self.chain_marks_of(&self.link_targets())
    }

    /// The circle each circle leads into, by their places: the wires the
    /// screen draws. One pass over the circles through a map of ids.
    #[must_use]
    pub fn link_targets(&self) -> Vec<Option<usize>> {
        let at: HashMap<u16, usize> = self.slots.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
        self.slots.iter().map(|s| s.link.and_then(|l| at.get(&l.to).copied())).collect()
    }

    /// [`PlaygroundState::chain_marks`] from the circles' `targets`, as
    /// [`PlaygroundState::link_targets`] gives them — for a frame that
    /// wants both.
    #[must_use]
    pub fn chain_marks_of(&self, targets: &[Option<usize>]) -> Vec<Option<(usize, usize)>> {
        let next = |i: usize| targets.get(i).copied().flatten();
        let mut led_into = vec![false; self.slots.len()];
        for i in 0..self.slots.len() {
            if let Some(n) = next(i) {
                led_into[n] = true;
            }
        }
        let mut marks = vec![None; self.slots.len()];
        let mut chains = 0;
        // The heads first, then what is left: chains that go round.
        let heads = (0..self.slots.len()).filter(|&i| !led_into[i] && next(i).is_some());
        let rings: Vec<usize> = (0..self.slots.len()).filter(|&i| led_into[i]).collect();
        for start in heads.chain(rings) {
            if marks[start].is_some() {
                continue;
            }
            chains += 1;
            let mut here = Some(start);
            let mut place = 0;
            while let Some(i) = here.filter(|&i| marks[i].is_none()) {
                place += 1;
                marks[i] = Some((chains, place));
                here = next(i);
            }
        }
        marks
    }

    /// Circle `index`'s transition under `link`: one time round in ticks,
    /// and how many ticks into its playing the next comes in.
    fn transition(&self, index: usize, link: Link, song: Song) -> Option<(i64, i64)> {
        let length = self.loop_ticks(index, song)?;
        let bar = song.tempo.signature_at(0).bar_ticks();
        let whole = if self.slots[index].once { length } else { length * i64::from(link.plays.max(1)) };
        Some((length, (whole - i64::from(link.start) * bar).max(0)))
    }

    /// Once a frame: deck A's circle followed, and as soon as it is heard
    /// its link's next is placed on deck B — the engine launches it at the
    /// transition's tick counted from that loop's own start, to the frame,
    /// as its rehearsal does, and begins the link's mix there. Placed
    /// early, so no late frame of the screen can miss the moment; placed
    /// again when the link is edited before it comes, and taken back when
    /// the link goes. A deck B already in use is waited for, and said once.
    pub(super) fn follow_chain(&mut self, song: Song, out: &mut Commands) -> Option<String> {
        let a = self.player_of(Deck::A);
        let b = self.player_of(Deck::B);
        let a_on = self.meter.view(a).slot;
        if a_on.is_none() || self.run.on != a_on {
            // Deck A let go or took another circle: a next still waiting
            // for the old one's moment would come in at once, or at a
            // moment that no longer means anything — it comes off.
            self.take_back_placed(b, out);
            self.run = Run { on: a_on, ..Run::default() };
        }
        let id = a_on?;
        // Landed, the next is the room's: an edit, an undo or an unlink
        // from here on leaves it, its mix and the crossfader alone — and
        // the engine drops one that crossed its landing on the way.
        if self.placed_landed(b) {
            self.learn_landed(b, song);
            return None;
        }
        let index = self.index_of(id)?;
        let next = self.slots[index].link.and_then(|link| Some((link, self.index_of(link.to)?)));
        let Some((link, to)) = next else {
            // The link went before its moment: the next placed comes off.
            self.take_back_placed(b, out);
            return None;
        };
        if self.run.placed == Some((link, self.slots[to].id)) {
            return None;
        }
        if self.run.placed.is_none() && self.on(b).is_some() {
            let first = !std::mem::replace(&mut self.run.waited, true);
            return first.then(|| "the chain waits \u{b7} deck B is in use".to_string());
        }
        let first_time = self.run.placed.is_none();
        if first_time {
            self.placements = self.placements.wrapping_add(1).max(1);
            self.run.placement = self.placements;
        }
        self.run.placed = Some((link, self.slots[to].id));
        // The room wins over the headphones: a rehearsal holding the
        // next's track lets go of it.
        let track = self.track_of(self.slots[to].id);
        if track.is_some() && [PlayerId::Preview, PlayerId::Next].into_iter().any(|p| self.on(p).and_then(|s| self.track_of(s)) == track) {
            self.stop_rehearsal(out);
        }
        // Refused here, not dropped by the engine without a word with its
        // mix waiting on it for ever.
        let source = match self.track_free(to, b).and_then(|()| self.source(to, song)) {
            Ok(source) => source,
            Err(why) => return Some(format!("the chain stops \u{b7} {why}")),
        };
        let (_, point) = self.transition(index, link, song)?;
        let bar = song.tempo.signature_at(0).bar_ticks();
        let mix = Some((self.engine_x(1.0), i64::from(link.mix) * bar));
        self.give(b, &source);
        let placement = self.run.placement;
        self.stage_fx(b, to, out);
        out.push(MixerCommand::Playground(PlaygroundCommand::LaunchAt { player: b, source, after: a, ticks_into: point, mix, placement }));
        self.mix_asked(b);
        first_time.then(|| format!("next in the chain: {}", self.slots[to].name))
    }

    /// How long until the chain's next comes in and its mix begins, in
    /// seconds — while it waits for that moment; `None` once it is heard,
    /// or when no chain's mix waits. Counted from deck A's loop's start,
    /// as the engine counts the moment.
    #[must_use]
    pub fn next_in(&self, song: Song) -> Option<f64> {
        let b = self.player_of(Deck::B);
        if self.mix.is_none() || self.meter.mix().is_some() {
            return None;
        }
        let (link, _) = self.run.placed?;
        if self.placed_landed(b) {
            return None;
        }
        let a = self.meter.view(self.player_of(Deck::A));
        let (_, point) = self.transition(self.index_of(a.slot?)?, link, song)?;
        Some(self.seconds((point - a.ticks as i64).max(0), song))
    }

    /// Whether the next placed on deck B `b` has begun, as the engine
    /// says.
    fn placed_landed(&self, b: PlayerId) -> bool {
        self.run.placed.is_some() && self.meter.landed(b) == self.run.placement
    }

    /// The next has begun: should an edit that crossed its landing have
    /// told this side of another circle — the engine dropped it — this
    /// side learns what deck B plays, and the mix it runs.
    fn learn_landed(&mut self, b: PlayerId, song: Song) {
        let Some(slot) = self.meter.view(b).slot.filter(|&s| self.on(b) != Some(s)) else { return };
        let Some(source) = self.index_of(slot).and_then(|i| self.source(i, song).ok()) else { return };
        self.give(b, &source);
        if self.meter.mix().is_some() {
            self.mix_asked(b);
        }
    }

    /// The next placed on deck B `b` comes off — while it still waits for
    /// its moment, which the engine judges: one already heard is the
    /// room's and stays, and this side keeps it as the meter shows it.
    fn take_back_placed(&mut self, b: PlayerId, out: &mut Commands) {
        let Some((_, placed)) = self.run.placed.take() else { return };
        if self.on(b) != Some(placed) || self.meter.landed(b) == self.run.placement {
            return;
        }
        out.push(MixerCommand::Playground(PlaygroundCommand::Unplace { player: b, placement: self.run.placement }));
        self.drop_mix_into(b);
        // Forgotten once the meter shows the deck empty (see `follow`).
        if let Some(given) = self.given[b.index()].as_mut() {
            given.confirmed = true;
        }
    }

    /// Rehearse circle `index`'s link on the cue: see the module's notes.
    pub fn rehearse(&mut self, index: usize, song: Song, out: &mut Commands) -> Result<(), String> {
        let name = self.slots.get(index).map_or_else(String::new, |s| s.name.clone());
        let link = self.slots.get(index).and_then(|s| s.link).ok_or_else(|| format!("{name} leads nowhere \u{b7} L links it"))?;
        let to = self.index_of(link.to).ok_or_else(|| "the circle it led into is gone".to_string())?;
        // A song track plays on one player at a time: a deck holding it
        // keeps it.
        for i in [index, to] {
            let deck = Deck::BOTH.into_iter().find(|&d| {
                let on = self.on(self.player_of(d)).and_then(|s| self.track_of(s));
                on.is_some() && on == self.track_of(self.slots[i].id)
            });
            if let Some(deck) = deck {
                return Err(format!("{}'s track is on deck {}", self.slots[i].name, deck.letter()));
            }
        }
        let (from, into) = (self.source(index, song)?, self.source(to, song)?);
        let (_, point) = self.transition(index, link, song).unwrap_or((1, 0));
        let bar = song.tempo.signature_at(0).bar_ticks();
        self.give(PlayerId::Preview, &from);
        self.give(PlayerId::Next, &into);
        self.stage_fx(PlayerId::Preview, index, out);
        self.stage_fx(PlayerId::Next, to, out);
        out.push(MixerCommand::Playground(PlaygroundCommand::Rehearse {
            from,
            into,
            lead_ticks: LEAD_BARS * bar,
            point_ticks: point,
            mix_ticks: i64::from(link.mix) * bar,
            tail_ticks: TAIL_BARS * bar,
        }));
        self.rehearsing = Some(Rehearsing { from: self.slots[index].id, heard: false });
        Ok(())
    }

    /// The circle whose link is being rehearsed, by its place.
    #[must_use]
    pub fn rehearsing(&self) -> Option<usize> {
        self.index_of(self.rehearsing?.from)
    }

    /// The rehearsal stopped, at once. Answers whether one ran.
    pub fn stop_rehearsal(&mut self, out: &mut Commands) -> bool {
        if self.rehearsing.take().is_none() {
            return false;
        }
        self.given[PlayerId::Next.index()] = None;
        self.cut(PlayerId::Preview, out);
        true
    }

    /// Once a frame: a rehearsal heard through to its end goes round again,
    /// with the link as it is now — an edit made while it played is heard
    /// the next time through.
    pub(super) fn follow_rehearsal(&mut self, song: Song, out: &mut Commands) {
        let Some(mut r) = self.rehearsing else { return };
        let (preview, next) = (self.meter.view(PlayerId::Preview), self.meter.view(PlayerId::Next));
        if preview.slot == Some(r.from) {
            r.heard = true;
            self.rehearsing = Some(r);
        } else if r.heard && preview.slot.is_none() && next.slot.is_none() {
            match self.index_of(r.from) {
                Some(index) if self.rehearse(index, song, out).is_ok() => {}
                _ => {
                    self.stop_rehearsal(out);
                }
            }
        }
    }
}
