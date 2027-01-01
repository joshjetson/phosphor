//! The song's own settings compared: tempo and its changes, signature,
//! key, chords, sections, length and the loop brace.

use phosphor_core::tempo_map::{bpm_words, TempoMap};

use super::{Change, Side};

/// `before → after`, when they differ.
pub(super) fn changed<T: PartialEq + std::fmt::Display>(area: &'static str, what: &str, before: T, after: T, unit: &str) -> Option<Change> {
    (before != after).then(|| Change::new(area, format!("{what} {before} \u{2192} {after}{unit}")))
}

/// The bars from the top of the song to `end`, a bar begun counting whole.
pub(super) fn bars_to(map: &TempoMap, end: i64) -> i64 {
    map.bar_at(map.bar_at_or_after(end))
}

/// The song's length in bars, as the arrangement ends it — or 0 for a
/// song with nothing in it.
pub(crate) fn bars(tracks: &[crate::state::TrackState], map: &TempoMap) -> i64 {
    crate::timeline::arranged_end(tracks, map).map_or(0, |end| bars_to(map, end))
}

/// The song-wide changes from `a` to `b`.
pub(super) fn compare(a: &Side<'_>, b: &Side<'_>) -> Vec<Change> {
    let (fa, fb) = (&a.opened.file, &b.opened.file);
    let (ma, mb) = (&a.opened.song.tempo, &b.opened.song.tempo);
    let mut changes = Vec::new();
    changes.extend(changed("tempo", "tempo", bpm_words(ma.base_centibpm()), bpm_words(mb.base_centibpm()), " bpm"));
    // The first point is the song's own tempo and signature, not a change.
    let later = |n: usize| n.saturating_sub(1);
    changes.extend(changed("tempo", "tempo changes", later(ma.tempos().len()), later(mb.tempos().len()), ""));
    changes.extend(changed("tempo", "time signature", ma.signature_at(0), mb.signature_at(0), ""));
    changes.extend(changed("tempo", "signature changes", later(ma.meters().len()), later(mb.meters().len()), ""));
    let key = |f: &crate::session::SessionFile| {
        crate::chords::ChordTrack::from_saved(&f.chords, f.key.as_ref()).key().map_or_else(|| "none".to_string(), |k| k.name())
    };
    changes.extend(changed("key", "key", key(fa), key(fb), ""));
    changes.extend(changed("chords", "chords", fa.chords.len(), fb.chords.len(), ""));
    let sections = |m: &TempoMap| m.sections().iter().map(|s| s.name.to_string()).collect::<Vec<_>>().join(", ");
    let (sa, sb) = (sections(ma), sections(mb));
    if sa != sb {
        let shown = |s: String| if s.is_empty() { "none".to_string() } else { s };
        changes.push(Change::new("sections", format!("sections {} \u{2192} {}", shown(sa), shown(sb))));
    }
    changes.extend(changed("length", "length", bars(a.tracks(), ma), bars(b.tracks(), mb), " bars"));
    let brace = |f: &crate::session::SessionFile, m: &TempoMap| {
        let (start, end) = f.transport.loop_ticks();
        format!("bars {}-{}", m.bar_at(start) + 1, bars_to(m, end))
    };
    changes.extend(changed("loop", "loop brace", brace(fa, ma), brace(fb, mb), ""));
    changes.extend(changed("rate", "sample rate", fa.transport.sample_rate, fb.transport.sample_rate, " Hz"));
    changes
}
