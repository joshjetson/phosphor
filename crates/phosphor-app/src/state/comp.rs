//! Comping: one performance put together from the best stretch of each
//! take.
//!
//! A comp is a run of audio clips, each starting where the one before it
//! ends, that share one stack of takes — the same takes, heard from the
//! same place in each — and each piece plays a take of its own. That is
//! what the razor leaves when it cuts a clip, so a comp is pieces the way
//! Pro Tools and Cubase leave them on the track: every edit a clip takes —
//! a move, a trim, a copy, a fade, the brace's scissors, undo, the session
//! — takes a comp with it, and the engine plays the pieces, and the
//! crossfades on their seams, as it plays any clips.
//!
//! Two rules keep a comp honest. A seam between two pieces of the same take
//! is no seam: they are joined back into one piece, because a crossfade of
//! a take with itself would swell (see `phosphor_core::fade`). A seam
//! between two takes is a short equal-power crossfade, centred on it — two
//! takes are two different sounds — unless the player has shaped that
//! crossfade, which is then theirs and kept.
//!
//! Everything here is a function of the clips and the song's [`TempoMap`];
//! the front end owns the keys, the undo step and the engine.

use std::ops::RangeInclusive;

use phosphor_core::fade::Fade;
use phosphor_core::tempo_map::TempoMap;

use super::audio_fade::{butting_after, butting_before, CROSS_SHAPE};
use super::{frames_between, AudioClip, AudioTake, Clip};

/// How long the crossfade on a seam between two takes is, in seconds: ten
/// milliseconds, centred on the seam, so it starts five before it — before
/// a breath or a pick a grid line would otherwise clip.
pub const SEAM_SECONDS: f64 = 0.010;

/// A comp: the pieces `head..=tail` of a track's clips, in song order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comp {
    pub head: usize,
    pub tail: usize,
}

/// A stretch of a comp: from and to, in song ticks, and the take it plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    pub from: i64,
    pub to: i64,
    pub take: usize,
}

fn audio(clips: &[Clip], idx: usize) -> Option<&AudioClip> {
    clips.get(idx)?.audio.as_ref()
}

/// Whether clip `b` carries on clip `a`'s stack: it starts where `a` ends,
/// holds the same takes, and hears them from where `a` has reached.
fn shares_stack(clips: &[Clip], a: usize, b: usize, map: &TempoMap) -> bool {
    let (Some(ca), Some(cb)) = (clips.get(a), clips.get(b)) else { return false };
    let (Some(x), Some(y)) = (&ca.audio, &cb.audio) else { return false };
    ca.end_tick() == cb.start_tick
        && x.takes == y.takes
        && x.sync == y.sync
        && x.bpm == y.bpm
        && (x.trim + x.trim_moved(ca.start_tick, cb.start_tick, map) - y.trim).abs() <= 1
}

impl Comp {
    /// The comp clip `idx` is a piece of — itself alone when no neighbour
    /// shares its stack — or `None` when it is not a recording. A walk out
    /// from it, a halving search a step, on a key or a frame.
    #[must_use]
    pub fn of(clips: &[Clip], idx: usize, map: &TempoMap) -> Option<Self> {
        audio(clips, idx)?;
        let (mut head, mut tail) = (idx, idx);
        while let Some(b) = butting_before(clips, head).filter(|&b| shares_stack(clips, b, head, map)) {
            head = b;
        }
        while let Some(a) = butting_after(clips, tail).filter(|&a| shares_stack(clips, tail, a, map)) {
            tail = a;
        }
        Some(Self { head, tail })
    }

    #[must_use]
    pub fn pieces(self) -> RangeInclusive<usize> {
        self.head..=self.tail
    }

    #[must_use]
    pub fn start(self, clips: &[Clip]) -> i64 {
        clips.get(self.head).map_or(0, |c| c.start_tick)
    }

    #[must_use]
    pub fn end(self, clips: &[Clip]) -> i64 {
        clips.get(self.tail).map_or(0, Clip::end_tick)
    }

    /// The takes every piece holds, oldest first.
    #[must_use]
    pub fn takes(self, clips: &[Clip]) -> &[AudioTake] {
        audio(clips, self.head).map_or(&[], |a| a.takes.as_slice())
    }

    /// Which take plays where, piece by piece.
    #[must_use]
    pub fn stretches(self, clips: &[Clip]) -> Vec<Stretch> {
        self.pieces()
            .filter_map(|i| {
                let c = clips.get(i)?;
                Some(Stretch { from: c.start_tick, to: c.end_tick(), take: c.audio.as_ref()?.active })
            })
            .collect()
    }

    /// Whether it is a comp worth the name: more than one take to choose
    /// from.
    #[must_use]
    pub fn has_choice(self, clips: &[Clip]) -> bool {
        self.takes(clips).len() > 1
    }
}

/// The ticks a seam's crossfade lasts where it is: [`SEAM_SECONDS`] at the
/// tempo there, a tick at the least.
#[must_use]
pub fn seam_ticks(map: &TempoMap, seam: i64) -> i64 {
    (map.tick_at_seconds(map.seconds_at(seam) + SEAM_SECONDS) - seam).max(1)
}

/// Whether piece `b` plays straight on from piece `a`: the same take at the
/// same gain, and no fade of the player's between them — a comp's own seam
/// crossfade aside, which is no fade of theirs and goes with the seam.
fn plays_on(a: &Clip, b: &Clip) -> bool {
    let (Some(x), Some(y)) = (&a.audio, &b.audio) else { return false };
    x.active == y.active && x.gain == y.gain && !x.fades.fade_out.is_on() && (!y.fades.fade_in.is_on() || y.fades.cross)
}

fn renumber(clips: &mut [Clip]) {
    for (i, clip) in clips.iter_mut().enumerate() {
        clip.number = i + 1;
    }
}

/// At the seams of `comp` an edit made or changed — those `edited` says
/// yes to, by their tick — join the pieces that play on into each other,
/// and crossfade the seams left between two takes; a seam already
/// crossfaded keeps the player's crossfade. Every other seam — a cut the
/// player made with the razor, away from the edit — is theirs and left
/// as it is. Answers the comp as it now is.
pub fn settle(clips: &mut Vec<Clip>, comp: Comp, map: &TempoMap, edited: impl Fn(i64) -> bool) -> Comp {
    let mut tail = comp.tail.min(clips.len().saturating_sub(1));
    let mut i = comp.head;
    while i < tail {
        if !edited(clips[i + 1].start_tick) {
            i += 1;
            continue;
        }
        if plays_on(&clips[i], &clips[i + 1]) {
            let right = clips.remove(i + 1);
            let left = &mut clips[i];
            left.length_ticks += right.length_ticks;
            left.width = Clip::width_for(left.length_ticks);
            if let (Some(l), Some(r)) = (left.audio.as_mut(), right.audio) {
                l.fades.fade_out = r.fades.fade_out;
            }
            tail -= 1;
            continue;
        }
        let seam = clips[i + 1].start_tick;
        if let Some(a) = clips[i + 1].audio.as_mut() {
            if !a.fades.crosses() {
                a.fades.fade_in = Fade { ticks: seam_ticks(map, seam), shape: CROSS_SHAPE };
                a.fades.cross = true;
            }
        }
        i += 1;
    }
    renumber(clips);
    Comp { head: comp.head, tail }
}

/// Take `take` plays over `from..to` of `comp` — the swipe: the pieces cut
/// where the stretch begins and ends, those inside it playing that take,
/// joined with neighbours that play it too, every other boundary left
/// where it was. Answers the comp afterwards, or `None` when the stretch
/// misses it or there is no such take.
pub fn swipe(clips: &mut Vec<Clip>, comp: Comp, from: i64, to: i64, take: usize, map: &TempoMap) -> Option<Comp> {
    let (from, to) = (from.max(comp.start(clips)), to.min(comp.end(clips)));
    if to <= from || take >= comp.takes(clips).len() {
        return None;
    }
    let mut tail = comp.tail;
    for at in [from, to] {
        let inside = (comp.head..=tail).find(|&i| clips[i].start_tick < at && at < clips[i].end_tick());
        if let Some(i) = inside {
            let (left, right) = clips[i].cut_at(at, map)?;
            clips[i] = left;
            clips.insert(i + 1, right);
            tail += 1;
        }
    }
    for clip in &mut clips[comp.head..=tail] {
        if clip.start_tick >= from && clip.end_tick() <= to {
            if let Some(a) = clip.audio.as_mut() {
                a.active = take;
            }
        }
    }
    Some(settle(clips, Comp { head: comp.head, tail }, map, |seam| (from..=to).contains(&seam)))
}

/// Put `take`, recorded from song tick `take_start`, on top of every
/// piece's stack — one take, aligned once, so the pieces still share it.
/// Answers its place in the stack.
pub fn stack(clips: &mut [Clip], comp: Comp, take: AudioTake, take_start: i64, map: &TempoMap) -> usize {
    let head = &clips[comp.head];
    let take = match &head.audio {
        Some(a) => a.aligned(take, take_start, head.start_tick, map),
        None => take,
    };
    let mut at = 0;
    for clip in &mut clips[comp.head..=comp.tail] {
        if let Some(a) = clip.audio.as_mut() {
            a.takes.push(take.clone());
            at = a.takes.len() - 1;
        }
    }
    at
}

/// Reach `comp` out over `lo..hi`: its first piece's front edge moved back,
/// its last piece's end moved on, each playing what it played.
pub fn grow(clips: &mut [Clip], comp: Comp, lo: i64, hi: i64, map: &TempoMap) {
    let head = &mut clips[comp.head];
    if lo < head.start_tick {
        if let Some(a) = head.audio.as_mut() {
            a.shift_start(head.start_tick, lo, map);
        }
        head.length_ticks += head.start_tick - lo;
        head.start_tick = lo;
        head.width = Clip::width_for(head.length_ticks);
    }
    let tail = &mut clips[comp.tail];
    if hi > tail.end_tick() {
        tail.length_ticks = hi - tail.start_tick;
        tail.width = Clip::width_for(tail.length_ticks);
    }
}

/// Fold `comps` — in song order, none overlapping — into one comp: the
/// first's stack with every other take joined to it (each heard where it
/// was), and every stretch still playing what, and as loud as, it played.
/// Answers the comp it made.
pub fn fold(clips: &mut Vec<Clip>, comps: &[Comp], map: &TempoMap) -> Option<Comp> {
    let (first, last) = (*comps.first()?, *comps.last()?);
    let base = clips.get(first.head)?.clone();
    let base_audio = base.audio.as_ref()?;
    let rate = base_audio.rate();
    let mut takes = base_audio.takes.clone();
    // What each piece played: where, which take of the stack it now joins,
    // and how loud.
    let mut layout: Vec<(i64, i64, usize, f32)> = Vec::new();
    for comp in comps {
        let head = clips.get(comp.head)?;
        let head_audio = head.audio.as_ref()?;
        let shift = head_audio.trim - base_audio.trim + frames_between(map, head.start_tick, base.start_tick, rate);
        let places: Vec<usize> = head_audio
            .takes
            .iter()
            .map(|t| {
                let joined = AudioTake { skip: t.skip + shift, ..t.clone() };
                takes.iter().position(|have| *have == joined).unwrap_or_else(|| {
                    takes.push(joined);
                    takes.len() - 1
                })
            })
            .collect();
        for i in comp.pieces() {
            let piece = &clips[i];
            let a = piece.audio.as_ref()?;
            layout.push((piece.start_tick, piece.end_tick(), places[a.active], a.gain));
        }
    }
    let end = last.end(clips);
    let fade_out = clips.get(last.tail)?.audio.as_ref()?.fades.fade_out;
    let mut whole = base;
    whole.length_ticks = end - whole.start_tick;
    whole.width = Clip::width_for(whole.length_ticks);
    if let Some(a) = whole.audio.as_mut() {
        a.takes = takes;
        a.fades.fade_out = fade_out;
    }
    // Every piece out, from the back so the indices hold, and the one clip
    // in where the first was.
    let mut gone: Vec<usize> = comps.iter().flat_map(|c| c.pieces()).collect();
    gone.sort_unstable();
    for &i in gone.iter().rev() {
        clips.remove(i);
    }
    let at = first.head;
    clips.insert(at, whole);
    let mut comp = Comp { head: at, tail: at };
    for &(from, to, take, _) in &layout {
        comp = swipe(clips, comp, from, to, take, map).unwrap_or(comp);
    }
    for &(from, to, _, gain) in &layout {
        for clip in &mut clips[comp.head..=comp.tail] {
            if clip.start_tick >= from && clip.end_tick() <= to {
                if let Some(a) = clip.audio.as_mut() {
                    a.gain = gain;
                }
            }
        }
    }
    // Every seam of a fold is the fold's own.
    Some(settle(clips, comp, map, |_| true))
}

/// Take take `take` out of `comp`'s stack. A stretch that played it plays
/// the newest take left instead. The last take is never taken: a comp of
/// none is a clip with nothing in it. Answers the comp afterwards.
pub fn delete_take(clips: &mut Vec<Clip>, comp: Comp, take: usize, map: &TempoMap) -> Option<Comp> {
    let count = comp.takes(clips).len();
    if count < 2 || take >= count {
        return None;
    }
    let newest = count - 2;
    // The seams round each piece that played it: the ones the delete
    // changes.
    let mut edited = Vec::new();
    for clip in &mut clips[comp.head..=comp.tail] {
        let (start, end) = (clip.start_tick, clip.end_tick());
        if let Some(a) = clip.audio.as_mut() {
            a.takes.remove(take);
            a.take_removed(take);
            if a.active == take {
                edited.extend([start, end]);
            }
            a.active = match a.active {
                n if n == take => newest,
                n if n > take => n - 1,
                n => n,
            };
        }
    }
    Some(settle(clips, comp, map, |seam| edited.contains(&seam)))
}

#[cfg(test)]
#[path = "comp_tests.rs"]
mod tests;
