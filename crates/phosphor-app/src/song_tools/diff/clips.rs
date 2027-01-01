//! A track's clips compared: added, removed, moved, and what changed in
//! the ones that stayed — their length, and their notes counted.
//!
//! A clip is the same clip when it starts on the same tick. Of those left
//! over, one with exactly the same music in both songs is the same clip
//! moved; the rest were added or removed.

use phosphor_core::tempo_map::TempoMap;

use crate::song_tools::count;
use crate::state::Clip;

use super::Change;

/// Where a clip starts, as a player counts it: `bar 5`, or `bar 5 beat 3`
/// off the bar line.
pub(super) fn at(map: &TempoMap, tick: i64) -> String {
    let p = map.position(tick);
    if p.beat == 0 && p.tick_in_beat == 0 { format!("bar {}", p.bar + 1) } else { format!("bar {} beat {}", p.bar + 1, p.beat + 1) }
}

/// What a clip holds, in a few words: `8 notes`, or `audio`.
pub(super) fn holds(clip: &Clip) -> String {
    if clip.audio.is_some() { "audio".into() } else { count(clip.notes.len(), "note") }
}

/// How two clips' audio compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Audio {
    Same,
    /// Every setting the same, and every take the same sound, read from a
    /// file of another name: a recording moved into the song's folder.
    Moved,
    Edited,
}

/// How the audio of `a` and `b` compares. Not by `==`, which knows a take
/// by its buffer — and two songs read apart never share one — but as the
/// song saves them, and then by the sound itself.
fn audio(a: &Clip, b: &Clip) -> Audio {
    let saved = |c: &Clip, paths: bool| {
        c.audio.as_ref().map(crate::audio_track::session::SessionAudio::from_clip).and_then(|mut s| {
            if !paths {
                s.takes.iter_mut().for_each(|t| t.path.clear());
            }
            serde_json::to_value(s).ok()
        })
    };
    if saved(a, true) == saved(b, true) {
        return Audio::Same;
    }
    let sounds = |c: &Clip| c.audio.as_ref().map(|x| x.takes.iter().map(|t| t.pcm.clone()).collect::<Vec<_>>()).unwrap_or_default();
    let (x, y) = (sounds(a), sounds(b));
    // Compared sample by sample: an offline tool, once per clip pair.
    let same_sound = x.len() == y.len()
        && x.iter().zip(&y).all(|pair| match pair {
            (Some(p), Some(q)) => p.channels == q.channels && p.sample_rate == q.sample_rate && p.data == q.data,
            _ => false,
        });
    if same_sound && saved(a, false) == saved(b, false) { Audio::Moved } else { Audio::Edited }
}

/// Whether two clips hold the same music, wherever they start.
fn same_music(a: &Clip, b: &Clip) -> bool {
    a.length_ticks == b.length_ticks
        && a.notes == b.notes
        && a.controls == b.controls
        && audio(a, b) != Audio::Edited
        && a.loop_ticks == b.loop_ticks
        && a.groove == b.groove
}

/// What changed in a clip that stayed where it was.
fn edited(map: &TempoMap, a: &Clip, b: &Clip) -> Option<String> {
    let mut what = Vec::new();
    if a.length_ticks != b.length_ticks {
        let bars = |c: &Clip| super::song::bars_to(map, c.start_tick + c.length_ticks) - map.bar_at(c.start_tick);
        what.push(format!("length {} \u{2192} {} bars", bars(a), bars(b)));
    }
    if a.notes.len() != b.notes.len() {
        what.push(format!("{} \u{2192} {} notes", a.notes.len(), b.notes.len()));
    } else if a.notes != b.notes {
        // As many notes, but not the same ones: how many differ.
        let moved = a.notes.iter().zip(&b.notes).filter(|(x, y)| x != y).count();
        what.push(format!("{} of {} changed", count(moved, "note"), a.notes.len()));
    }
    match audio(a, b) {
        Audio::Same => {}
        Audio::Moved => what.push("file moved (same audio)".into()),
        Audio::Edited => what.push("audio edited".into()),
    }
    if a.controls != b.controls {
        what.push("recorded controllers changed".into());
    }
    if a.loop_ticks != b.loop_ticks {
        what.push(if b.loop_ticks.is_some() { "now loops" } else { "no longer loops" }.into());
    }
    if a.groove != b.groove {
        what.push("groove changed".into());
    }
    (!what.is_empty()).then(|| what.join(", "))
}

/// Every clip change from `a` (in a song of `ma`) to `b` (of `mb`).
pub(super) fn compare(ma: &TempoMap, a: &[Clip], mb: &TempoMap, b: &[Clip]) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut left: Vec<usize> = Vec::new();
    let mut taken = vec![false; b.len()];
    for (i, clip) in a.iter().enumerate() {
        match b.iter().enumerate().position(|(j, other)| !taken[j] && other.start_tick == clip.start_tick) {
            Some(j) => {
                taken[j] = true;
                if let Some(words) = edited(mb, clip, &b[j]) {
                    changes.push(Change::new("clip", format!("clip at {}: {words}", at(mb, clip.start_tick))));
                }
            }
            None => left.push(i),
        }
    }
    let mut added: Vec<usize> = (0..b.len()).filter(|&j| !taken[j]).collect();
    for i in left {
        match added.iter().position(|&j| same_music(&a[i], &b[j])) {
            Some(index) => {
                let j = added.remove(index);
                let from = at(ma, a[i].start_tick);
                changes.push(Change::new("clip", format!("clip moved {from} \u{2192} {} ({})", at(mb, b[j].start_tick), holds(&b[j]))));
            }
            None => changes.push(Change::new("clip", format!("\u{2212} clip at {} ({})", at(ma, a[i].start_tick), holds(&a[i])))),
        }
    }
    for j in added {
        changes.push(Change::new("clip", format!("+ clip at {} ({})", at(mb, b[j].start_tick), holds(&b[j]))));
    }
    changes
}
