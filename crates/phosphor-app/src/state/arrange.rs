//! Arranging: the song's sections as stretches that carry their music.
//!
//! The sections row of the ruler names the song's parts; this is what makes
//! those names handles. `J`/`K` swap a section with its neighbour — its
//! notes, tempo changes, signatures and name go, the neighbour closes up
//! behind it, the way Logic's arrangement track and Studio One's arranger
//! move a part — and `y`/`p` copy one and stamp it at another bar.
//!
//! The music goes by the loop-section scissors' own rule
//! ([`super::section`]): a note belongs where its onset is, and travels
//! whole. The ruler's points go by [`RowPoint`]: each piece lifted takes
//! with it whatever tempo and signature were in force at its start, so a
//! verse at 90 stays at 90 wherever it lands, and what follows the moved
//! stretch keeps what it had. A tempo or signature point at the edge of a
//! moved stretch that says what the point before it says is dropped.
//!
//! Everything here is a function of the navigation state and the song's
//! [`TempoMap`]; the front end owns the keys, the undo step (one
//! [`super::undo::UndoScope::Arrangement`] for the whole gesture), the
//! engine and the flashes.

use std::sync::Arc;

use phosphor_core::tempo_map::{MeterPoint, SectionPoint, TempoMap, TempoPoint};

use super::ruler::{index_at, RowPoint};
use super::{Edges, NavState, SectionClipboard};

/// What a new section is called, by how many there are already — the
/// order a song usually meets them in, then "section N". Typing replaces
/// it.
#[must_use]
pub fn default_name(map: &TempoMap) -> String {
    const NAMES: [&str; 5] = ["intro", "verse", "chorus", "bridge", "outro"];
    let n = map.sections().len();
    NAMES.get(n).map_or_else(|| format!("section {}", n + 1), |name| (*name).to_string())
}

/// Where section `index` runs: from its boundary to the next one, or the
/// song's end — the mark, else the bar line after its music (`music_end`).
/// `None` when that leaves it no length: the last section of a song whose
/// music stops before it starts.
#[must_use]
pub fn section_span(map: &TempoMap, index: usize, music_end: Option<i64>) -> Option<(i64, i64)> {
    let start = map.sections().get(index)?.tick;
    let stop = map.section_stop(index).or_else(|| music_end.map(|end| map.bar_at_or_after(end)))?;
    (stop > start).then_some((start, stop))
}

/// What the top bar calls section `index`: its name, and — when the song
/// has more than one of that name — which one it is, "verse 2".
#[must_use]
pub fn section_label(map: &TempoMap, index: usize) -> String {
    let sections = map.sections();
    let Some(name) = sections.get(index).map(|p| &p.name) else { return String::new() };
    let nth = sections[..=index].iter().filter(|p| &p.name == name).count();
    if sections.iter().filter(|p| &p.name == name).count() > 1 {
        format!("{name} {nth}")
    } else {
        name.to_string()
    }
}

/// "bars 9-16", or "bar 9".
#[must_use]
pub fn bars_words(map: &TempoMap, (start, end): (i64, i64)) -> String {
    let (first, last) = (map.bar_at(start) + 1, map.bar_at(end - 1) + 1);
    if first == last {
        format!("bar {first}")
    } else {
        format!("bars {first}-{last}")
    }
}

/// "intro (bars 1-4)".
#[must_use]
pub fn span_words(map: &TempoMap, name: &str, span: (i64, i64)) -> String {
    format!("{name} ({})", bars_words(map, span))
}

/// The section boundary put on (or renamed at) `tick`.
#[must_use]
pub fn name_section(map: &TempoMap, tick: i64, name: &str) -> TempoMap {
    let mut points = map.sections().to_vec();
    points.retain(|p| p.tick != tick);
    points.push(SectionPoint { tick, name: name.into() });
    SectionPoint::into_store(map, points)
}

/// The song's end marked at `tick` — or, when it is already there, taken
/// away again. Says which.
#[must_use]
pub fn toggle_end(map: &TempoMap, tick: i64) -> (TempoMap, bool) {
    let set = map.end() != Some(tick);
    (map.clone().with_sections(map.sections().to_vec(), set.then_some(tick)), set)
}

// ── Lifting and laying the ruler's points ──

/// One kind of point from a stretch of the song, ticks from its start, each
/// flagged when it sits on the stretch's edge — where, once laid, it may
/// turn out to repeat the value before it.
type Lifted<P> = Vec<(P, bool)>;

/// The points of kind `P` in `from..to`, with — when none is exactly at
/// `from` — one holding what is in force there.
fn lift<P: RowPoint<Store = TempoMap>>(map: &TempoMap, from: i64, to: i64) -> Lifted<P> {
    let mut out: Lifted<P> = Vec::new();
    if index_at::<P>(map, from).is_none() {
        if let Some(held) = P::in_force(map, from) {
            out.push((held.at(0), true));
        }
    }
    for p in P::of(map).iter().filter(|p| p.tick() >= from && p.tick() < to) {
        let tick = p.tick() - from;
        out.push((p.clone().at(tick), tick == 0));
    }
    out
}

/// `map` with `clear` emptied of points of kind `P` and each lifted piece
/// laid at its tick. With `keep_after`, what was in force at the end of
/// `clear` is held there, so the song past the stretch does not change.
/// On a value row, an edge point that says what the point before it says
/// goes.
fn lay<P: RowPoint<Store = TempoMap>>(map: &TempoMap, clear: (i64, i64), pieces: &[(i64, &Lifted<P>)], keep_after: bool) -> TempoMap {
    let mut points: Lifted<P> = P::of(map)
        .iter()
        .filter(|p| p.tick() < clear.0 || p.tick() >= clear.1)
        .map(|p| (p.clone(), false))
        .collect();
    if keep_after && index_at::<P>(map, clear.1).is_none() {
        if let Some(held) = P::in_force(map, clear.1) {
            points.push((held, true));
        }
    }
    for (at, lifted) in pieces {
        points.extend(lifted.iter().map(|(p, held)| {
            let tick = at + p.tick();
            (p.clone().at(tick), *held)
        }));
    }
    points.sort_by_key(|(p, _)| p.tick());
    let mut kept: Vec<P> = Vec::with_capacity(points.len());
    for (p, held) in points {
        if P::HOLDS_VALUE && held && kept.last().is_some_and(|before| before.same(&p)) {
            continue;
        }
        kept.push(p);
    }
    P::into_store(map, kept)
}

/// The tempo, signature and section points of a stretch, lifted together.
#[derive(Debug, Clone, PartialEq)]
struct Points {
    tempos: Lifted<TempoPoint>,
    meters: Lifted<MeterPoint>,
    sections: Lifted<SectionPoint>,
}

impl Points {
    fn lift(map: &TempoMap, from: i64, to: i64) -> Self {
        Self { tempos: lift(map, from, to), meters: lift(map, from, to), sections: lift(map, from, to) }
    }
}

/// `map` with `clear` emptied and the lifted stretches laid at their
/// ticks. The tempo and signature past `clear` keep what they had when
/// the song goes on past it (`goes_on`); the section past it only when
/// `section_after` says a section runs on there.
fn lay_all(map: &TempoMap, clear: (i64, i64), pieces: &[(i64, &Points)], goes_on: bool, section_after: bool) -> TempoMap {
    let tempos: Vec<_> = pieces.iter().map(|(at, p)| (*at, &p.tempos)).collect();
    let meters: Vec<_> = pieces.iter().map(|(at, p)| (*at, &p.meters)).collect();
    let sections: Vec<_> = pieces.iter().map(|(at, p)| (*at, &p.sections)).collect();
    let map = lay(map, clear, &tempos, goes_on);
    let map = lay(&map, clear, &meters, goes_on);
    lay(&map, clear, &sections, section_after)
}

// ── Moving and stamping sections ──

/// A section lifted with `y` on the sections row: its music, its points,
/// its length.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionCopy {
    pub name: Arc<str>,
    pub len: i64,
    pub music: SectionClipboard,
    points: Points,
}

/// What a move or a stamp did: the song's new map, the tracks whose clips
/// changed, and where the section that moved now starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Arranged {
    pub map: TempoMap,
    pub touched: Vec<usize>,
    pub at: i64,
}

impl NavState {
    /// Where the song's music ends, for the last section's length.
    fn music_end(&self) -> Option<i64> {
        crate::timeline::song_end(&self.tracks)
    }

    /// Whether anything of the song lies past `tick` — music, a ruler
    /// point, the end mark — whose tempo and signature an edit before it
    /// must leave alone.
    fn goes_on_past(&self, tick: i64) -> bool {
        let map = &self.tempo;
        let after = |t: i64| t > tick;
        self.music_end().is_some_and(after)
            || map.end().is_some_and(after)
            || map.tempos().iter().any(|p| after(p.tick))
            || map.meters().iter().any(|p| after(p.tick))
            || map.sections().iter().any(|p| after(p.tick))
    }

    /// The span of section `index` in this song.
    #[must_use]
    pub fn section_span(&self, index: usize) -> Option<(i64, i64)> {
        section_span(&self.tempo, index, self.music_end())
    }

    /// Why section `index` has no span, in words: past the end mark; the
    /// last section, holding chords or ruler points but no music to say
    /// where it stops; or truly empty.
    #[must_use]
    pub fn why_no_span(&self, index: usize) -> &'static str {
        let map = &self.tempo;
        let Some(from) = map.sections().get(index).map(|p| p.tick) else { return "no section here" };
        if map.end().is_some_and(|end| end <= from) {
            return "this section is past the end mark \u{00b7} e moves the end";
        }
        let holds = self.chords.points().iter().any(|p| p.tick >= from)
            || map.tempos().iter().any(|p| p.tick >= from && p.tick > 0)
            || map.meters().iter().any(|p| p.tick >= from && p.tick > 0);
        if holds {
            "the last section has no music to end it \u{00b7} e marks its end"
        } else {
            "the last section is empty \u{00b7} e marks the end"
        }
    }

    /// `J`/`K`: section `index` swapped with the one after it (`later`) or
    /// before it — music, tempo, signatures and names — the neighbour
    /// closing up behind. The clips change here; the new map is the
    /// caller's to install.
    pub fn swap_sections(&mut self, index: usize, later: bool) -> Result<Arranged, String> {
        let map = Arc::clone(&self.tempo);
        let (s, m, e) = self.swap_bounds(index, later)?;
        let (a, b) = (Points::lift(&map, s, m), Points::lift(&map, m, e));
        let next = lay_all(&map, (s, e), &[(s, &b), (s + e - m, &a)], self.goes_on_past(e), false);

        let whole = self.lift_for_swap((s, m, e));
        // Sections are musical units: their notes travel whole.
        let (music_a, music_b) = (self.yank_section_with(s, m, Edges::Whole), self.yank_section_with(m, e, Edges::Whole));
        let mut touched = self.clear_span(s, e);
        for (music, at) in [(&music_b, s), (&music_a, s + e - m)] {
            for track in self.paste_section(music, at, false) {
                if !touched.contains(&track) {
                    touched.push(track);
                }
            }
            // Laid into the cleared span: the curves go where the music did.
            self.paste_lanes(&music.lanes, at, music.len_ticks);
        }
        self.land_swapped(whole, &mut touched);
        let moved = if later { s + e - m } else { s };
        Ok(Arranged { map: next, touched, at: moved })
    }

    /// Where a `J`/`K` on section `index` reaches: the start of the first
    /// of the two sections it swaps, the boundary between them, and the end
    /// of the second — or why it cannot.
    pub fn swap_bounds(&self, index: usize, later: bool) -> Result<(i64, i64, i64), String> {
        let map = &self.tempo;
        let count = map.sections().len();
        let (first, second) = match (later, index) {
            (true, i) if i + 1 < count => (i, i + 1),
            (false, i) if i > 0 && i < count => (i - 1, i),
            (true, _) => return Err("this is the last section \u{00b7} K moves it earlier".to_string()),
            (false, _) => return Err("this is the first section \u{00b7} J moves it later".to_string()),
        };
        // The two run back to back from the first's boundary; the second
        // needs a length — the last section of a song whose music stops
        // before it, or a section past the end mark, has none.
        let (s, m) = (map.sections()[first].tick, map.sections()[second].tick);
        let (_, e) = self
            .section_span(second)
            .filter(|_| map.end().is_none_or(|end| end > m))
            .ok_or_else(|| self.why_no_span(second).to_string())?;
        Ok((s, m, e))
    }

    /// The first frozen track an edit over `start..end` would change: one
    /// with a note starting there, or one `landing` — a section on its way
    /// in — carries music for. Its frozen audio would play on unchanged.
    #[must_use]
    pub fn frozen_music_in(&self, start: i64, end: i64, landing: Option<&SectionClipboard>) -> Option<&str> {
        let lands_on = |index: usize| {
            landing.is_some_and(|section| {
                section.tracks.iter().any(|part| {
                    Some(part.track_id) == self.tracks[index].mixer_id && !(part.notes.is_empty() && part.controls.is_empty())
                })
            })
        };
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.frozen.is_some())
            .find(|&(index, t)| {
                lands_on(index)
                    || t.clips.iter().any(|c| {
                        c.tiled_notes().any(|n| (start..end).contains(&(c.start_tick + n.start_tick)))
                    })
            })
            .map(|(_, t)| t.name.as_str())
    }

    /// `y` on the sections row: section `index`, music and all.
    pub fn copy_section(&self, index: usize) -> Result<SectionCopy, String> {
        let point = self.tempo.sections().get(index).ok_or("no section here")?;
        let (start, end) = self.section_span(index).ok_or_else(|| self.why_no_span(index).to_string())?;
        Ok(SectionCopy {
            name: point.name.clone(),
            len: end - start,
            music: self.yank_section_with(start, end, Edges::Whole),
            points: Points::lift(&self.tempo, start, end),
        })
    }

    /// Whether stamping `copy` at `at` would land on anything: a note, or
    /// a section starting inside the stretch.
    #[must_use]
    pub fn stamp_replaces(&self, copy: &SectionCopy, at: i64) -> bool {
        let end = at + copy.len;
        let sections = self.tempo.sections().iter().any(|p| p.tick > at && p.tick < end);
        // Music or chords under it: a lane's curve is there wherever the
        // lane has points, and is not what the question is about.
        sections || !SectionClipboard { lanes: Vec::new(), ..self.yank_section(at, end) }.is_empty()
    }

    /// `p` on the sections row: `copy` stamped at `at`, replacing what was
    /// there — the house's paste, a slab of time laid over a slab of time.
    /// A section the stamp lands inside carries on after it, by name.
    pub fn stamp_section(&mut self, copy: &SectionCopy, at: i64) -> Arranged {
        let end = at + copy.len;
        let runs_on = self.tempo.section_at(end).is_some_and(|i| {
            self.section_span(i).is_some_and(|(_, stop)| stop > end)
        });
        let mut map = lay_all(&self.tempo, (at, end), &[(at, &copy.points)], self.goes_on_past(end), runs_on);
        // Stamped at or past the end mark: the end moves to cover it, or
        // the song as exported would stop short of what was just laid.
        if map.end().is_some_and(|mark| end > mark) {
            let sections = map.sections().to_vec();
            map = map.with_sections(sections, Some(end));
        }
        let touched = self.paste_section(&copy.music, at, true);
        Arranged { map, touched, at }
    }

    /// Every instrument track's music in `start..end` taken away, and the
    /// clips that leaves empty with it — the containers of music that is
    /// about to land somewhere else. A clip that was empty before stays.
    fn clear_span(&mut self, start: i64, end: i64) -> Vec<usize> {
        let empty_before: Vec<Vec<i64>> = self
            .tracks
            .iter()
            .map(|t| t.clips.iter().filter(|c| holds_nothing(c)).map(|c| c.start_tick).collect())
            .collect();
        let touched = self.remove_section_with(start, end, Edges::Whole);
        for &i in &touched {
            let was_empty = &empty_before[i];
            self.tracks[i].clips.retain(|c| {
                let inside = c.start_tick >= start && c.start_tick + c.length_ticks <= end;
                !(inside && holds_nothing(c) && !was_empty.contains(&c.start_tick))
            });
            for (n, clip) in self.tracks[i].clips.iter_mut().enumerate() {
                clip.number = n + 1;
            }
        }
        touched
    }
}

fn holds_nothing(clip: &super::Clip) -> bool {
    clip.notes.is_empty() && clip.hidden_notes.is_empty() && clip.controls.is_empty() && clip.audio.is_none()
}

#[cfg(test)]
mod tests;
