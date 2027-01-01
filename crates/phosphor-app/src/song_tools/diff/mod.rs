//! `phosphor --diff a.phos b.phos`: what changed between two saves of a
//! song, in plain words, grouped by strip.
//!
//! Both songs are read the way opening them reads them
//! ([`crate::export::headless::open`]), so the comparison is of the songs
//! as they play — an old file's legacy fields already read into today's
//! shape — and never of the JSON's spelling. The song's own settings come
//! first, then the strips in mixer order — tracks, groups, returns, the
//! master — and a strip with nothing changed is not mentioned. `+` is
//! added, `−` removed, `before → after` a change.
//!
//! A track is the same track in both when it has the same name; of those
//! left, one in the same place among them on the same instrument is the
//! same track renamed. Returns are matched by their slot, which a rename
//! or a reorder never changes.

mod chain;
mod clips;
mod order;
mod song;
mod track;

pub(crate) use song::bars;

use serde::Serialize;

use crate::export::headless::Opened;
use crate::state::{NavState, TrackState};

/// One change, with the area it is in — `tempo`, `order`, `instrument`,
/// `effect`, `mixer`, `send`, `clip`, `automation` — for a script to sort by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub area: &'static str,
    pub text: String,
}

impl Change {
    fn new(area: &'static str, text: impl Into<String>) -> Self {
        Self { area, text: text.into() }
    }
}

/// What happened to one strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Added,
    Removed,
    Changed,
}

/// One strip's changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Strip {
    /// How the strip is named in the later song (the earlier, when removed).
    pub name: String,
    /// `track`, `group`, `return` or `master`.
    pub kind: &'static str,
    pub status: Status,
    /// The strip's name in the earlier song, when it was renamed.
    pub renamed_from: Option<String>,
    pub changes: Vec<Change>,
}

/// Everything that changed between two songs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diff {
    pub before: String,
    pub after: String,
    pub song: Vec<Change>,
    pub strips: Vec<Strip>,
}

/// One side of the comparison: the song, and its rows as the screen would
/// hold them, for the returns' letters and names.
pub(super) struct Side<'a> {
    pub opened: &'a Opened,
    pub nav: NavState,
}

impl<'a> Side<'a> {
    fn of(opened: &'a Opened) -> Self {
        Self { opened, nav: NavState::new(crate::session_load::screen_rows(opened.song.tracks.clone())) }
    }

    fn tracks(&self) -> &[TrackState] {
        &self.nav.tracks
    }

    /// The saved track behind row `row`, when it is one of the file's own:
    /// the file keeps its tracks in their rows' order, without the groups
    /// and the buses, which it writes apart.
    fn saved(&self, row: usize) -> Option<&crate::session::SessionTrack> {
        let own = |t: &TrackState| !t.is_group() && !t.is_bus();
        if !own(&self.tracks()[row]) {
            return None;
        }
        self.opened.file.tracks.get(self.tracks()[..row].iter().filter(|t| own(t)).count())
    }
}

use super::strip_kind as kind;

/// Which rows of `before` and `after` are the same strip: pairs of rows,
/// then the rows only one side has.
fn pair(before: &[TrackState], after: &[TrackState]) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let mut pairs = Vec::new();
    let mut taken = vec![false; after.len()];
    let mut left = Vec::new();
    // The same strip by what cannot change under it: the master, a return's
    // slot; then a track or a group by its name.
    let same = |a: &TrackState, b: &TrackState| match (a.return_slot(), b.return_slot()) {
        (Some(x), Some(y)) => x == y,
        (None, None) => kind(a) == kind(b) && (a.is_master() || a.name == b.name),
        _ => false,
    };
    for (row, a) in before.iter().enumerate() {
        match after.iter().enumerate().position(|(at, b)| !taken[at] && same(a, b)) {
            Some(at) => {
                taken[at] = true;
                pairs.push((row, at));
            }
            None => left.push(row),
        }
    }
    // Renames: what is left on each side, in order, of one kind and — for
    // a track — on one instrument.
    let mut removed = Vec::new();
    let mut unpaired: Vec<usize> = (0..after.len()).filter(|&at| !taken[at]).collect();
    for row in left {
        let a = &before[row];
        let found = unpaired.iter().position(|&at| kind(&after[at]) == kind(a) && after[at].instrument_type == a.instrument_type);
        match found {
            Some(index) => pairs.push((row, unpaired.remove(index))),
            None => removed.push(row),
        }
    }
    pairs.sort_by_key(|&(_, at)| at);
    (pairs, removed, unpaired)
}

/// A strip's name as the diff shows it: `bass`, `group keys`, `return A
/// rvb`, `master`.
fn strip_name(side: &Side<'_>, row: usize) -> String {
    let name = super::strip_name(&side.nav, row);
    if side.tracks()[row].is_group() { format!("group {name}") } else { name }
}

/// What changed from `before` to `after`.
#[must_use]
pub fn between(before: &Opened, after: &Opened) -> Diff {
    let (a, b) = (Side::of(before), Side::of(after));
    let (pairs, removed, added) = pair(a.tracks(), b.tracks());
    let moves = order::moved(a.tracks(), b.tracks(), &pairs);
    let mut strips = Vec::new();
    for (row, at) in pairs {
        let mut changes: Vec<Change> =
            moves.iter().filter(|(to, _)| *to == at).map(|(_, words)| Change::new("order", words.clone())).collect();
        changes.extend(track::compare(&a, row, &b, at));
        let (old, new) = (strip_name(&a, row), strip_name(&b, at));
        let renamed_from = (old != new).then_some(old);
        if !changes.is_empty() || renamed_from.is_some() {
            strips.push((at, Strip { name: new, kind: kind(&b.tracks()[at]), status: Status::Changed, renamed_from, changes }));
        }
    }
    for at in added {
        let changes = vec![Change::new("strip", format!("+ {}", track::summary(&b, at)))];
        strips.push((at, Strip { name: strip_name(&b, at), kind: kind(&b.tracks()[at]), status: Status::Added, renamed_from: None, changes }));
    }
    // A removed strip stands where it stood, among the later song's rows.
    for row in removed {
        let changes = vec![Change::new("strip", format!("\u{2212} {}", track::summary(&a, row)))];
        let strip = Strip { name: strip_name(&a, row), kind: kind(&a.tracks()[row]), status: Status::Removed, renamed_from: None, changes };
        strips.push((row.min(b.tracks().len()), strip));
    }
    strips.sort_by_key(|(at, strip)| (kind_rank(strip.kind), *at));
    Diff {
        before: before.path.display().to_string(),
        after: after.path.display().to_string(),
        song: song::compare(&a, &b),
        strips: strips.into_iter().map(|(_, strip)| strip).collect(),
    }
}

/// Mixer order: tracks and groups as they stand, then returns, then the
/// master.
fn kind_rank(kind: &str) -> u8 {
    match kind {
        "return" => 1,
        "master" => 2,
        _ => 0,
    }
}

/// `--diff`'s exit code when it could not compare — a song that would not
/// read, or arguments that make no sense — as diff(1) has it.
pub const TROUBLE: i32 = 2;

impl Diff {
    /// Whether the two songs play the same: nothing to say.
    #[must_use]
    pub fn is_same(&self) -> bool {
        self.song.is_empty() && self.strips.is_empty()
    }

    /// `--diff`'s exit code, as diff(1) has it: 0 the same, 1 different
    /// ([`TROUBLE`] is the third).
    #[must_use]
    pub fn exit_code(&self) -> i32 {
        i32::from(!self.is_same())
    }

    /// The one line that ends the listing: how many strips changed, were
    /// added and removed — or that nothing did.
    #[must_use]
    pub fn summary(&self) -> String {
        let of = |status| self.strips.iter().filter(|s| s.status == status).count();
        let (changed, added, removed) = (of(Status::Changed), of(Status::Added), of(Status::Removed));
        if self.is_same() {
            return "no differences \u{00b7} the two songs play the same".into();
        }
        let mut parts = Vec::new();
        if !self.song.is_empty() {
            parts.push("song settings changed".to_string());
        }
        if changed > 0 {
            parts.push(format!("{} changed", super::count(changed, "strip")));
        }
        if added > 0 {
            parts.push(format!("{added} added"));
        }
        if removed > 0 {
            parts.push(format!("{removed} removed"));
        }
        parts.join(" \u{00b7} ")
    }

    /// The listing the terminal shows.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("before  {}", self.before), format!("after   {}", self.after), String::new()];
        if !self.song.is_empty() {
            lines.push("song".into());
            lines.extend(self.song.iter().map(|c| format!("  {}", c.text)));
        }
        for strip in &self.strips {
            lines.push(match (&strip.renamed_from, strip.status) {
                (Some(old), _) => format!("{} (was {old})", strip.name),
                (None, Status::Added) => format!("{} (added)", strip.name),
                (None, Status::Removed) => format!("{} (removed)", strip.name),
                (None, Status::Changed) => strip.name.clone(),
            });
            lines.extend(strip.changes.iter().map(|c| format!("  {}", c.text)));
        }
        if lines.len() > 3 {
            lines.push(String::new());
        }
        lines.push(self.summary());
        lines
    }

    /// The diff for a script.
    #[must_use]
    pub fn json(&self) -> serde_json::Value {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        value["summary"] = self.summary().into();
        value
    }
}

#[cfg(test)]
mod tests;
