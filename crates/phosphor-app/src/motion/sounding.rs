//! What the track the player is on is sounding right now — the notes its
//! clip plays under the playhead and the keys held down on it — and the
//! chord they make, when they make one cleanly. The transport says it:
//! `SOUNDING Dm7  D3 F3 A3 C4`.
//!
//! The notes are held a moment after the last one ends, so a gap between
//! two chords does not blink the readout empty. The chord is named again
//! only when the notes change: once a chord, not once a frame.

use phosphor_core::transport::TransportSnapshot;

use crate::state::NavState;

/// How long the last notes stay up after they stop.
pub const HOLD_MS: u64 = 150;

/// The readout's memory between frames.
#[derive(Debug, Default, Clone)]
pub struct Sounding {
    /// The row it reads, when one is an instrument the player is on.
    pub track: Option<usize>,
    /// The notes sounding, a bit a pitch.
    pub notes: u128,
    /// The track plays a drum machine: its notes are sounds, not pitches.
    pub drums: bool,
    /// The newest note its clip has played, while the song plays: for an
    /// envelope's picture to show where that voice is in it.
    pub newest: Option<Struck>,
    /// The chord the notes make, named once for these notes.
    chord: Option<String>,
    named: u128,
    heard_ms: u64,
    /// The keys played into the track: the newest one, as a clip's newest
    /// note is read, for the envelope's dot to follow a note played live.
    played: Played,
}

/// The newest key played into the track: which, when it went down, and
/// when it came up; and the keys held last frame, to see a new one.
#[derive(Debug, Default, Clone, Copy)]
struct Played {
    pitch: Option<u8>,
    down_ms: u64,
    up_ms: Option<u64>,
    held: u128,
}

impl Played {
    /// Read the keys held now: a key not held last frame is the newest
    /// played — the highest, when several went down together — and the
    /// newest coming up lets its voice go.
    fn update(&mut self, keys: u128, now_ms: u64) {
        let pressed = keys & !self.held;
        if pressed != 0 {
            *self = Self { pitch: Some(127 - pressed.leading_zeros() as u8), down_ms: now_ms, up_ms: None, held: keys };
            return;
        }
        if let Some(p) = self.pitch.filter(|_| self.up_ms.is_none()) {
            if keys & 1u128 << p == 0 {
                self.up_ms = Some(now_ms);
            }
        }
        self.held = keys;
    }

    /// The newest key as a note struck: seconds since it went down, and for
    /// how long it was held once it came up.
    fn struck(&self, now_ms: u64) -> Option<Struck> {
        self.pitch?;
        let seconds = |ms: u64| ms as f64 / 1000.0;
        Some(Struck { since: seconds(now_ms.saturating_sub(self.down_ms)), held: self.up_ms.map(|up| seconds(up - self.down_ms)) })
    }
}

impl Sounding {
    /// Read the track again for the frame about to be drawn.
    pub fn update(&mut self, nav: &NavState, snap: &TransportSnapshot, now_ms: u64) {
        let track = reading_track(nav);
        if track != self.track {
            *self = Self { track, ..Self::default() };
        }
        let Some(ti) = track else { return };
        let row = &nav.tracks[ti];
        let mut bits = 0u128;
        self.newest = None;
        if snap.playing {
            if let Some(ci) = nav.clip_at(ti, snap.position_ticks) {
                bits = crate::state::note_order::sounding_bits(nav, &row.clips[ci], snap.position_ticks);
                self.newest = newest(nav, &row.clips[ci], snap.position_ticks);
            }
        }
        let keys = if row.is_midi_target() { nav.live_keys.bits() } else { 0 };
        bits |= keys;
        // A key played live is a note struck too: the newer of it and the
        // clip's newest note is the voice the envelope follows.
        self.played.update(keys, now_ms);
        if let Some(live) = self.played.struck(now_ms) {
            if self.newest.is_none_or(|clip| live.since < clip.since) {
                self.newest = Some(live);
            }
        }
        self.drums = row.instrument_type == Some(crate::state::InstrumentType::DrumRack);
        if bits != 0 {
            self.notes = bits;
            self.heard_ms = now_ms;
        } else if now_ms.saturating_sub(self.heard_ms) > HOLD_MS {
            self.notes = 0;
        }
        if self.notes != self.named {
            self.named = self.notes;
            self.chord = if self.drums { None } else { chord_of(self.notes) };
        }
    }

    /// The chord the notes make, when they make one.
    #[must_use]
    pub fn chord(&self) -> Option<&str> {
        self.chord.as_deref()
    }

    /// The newest note played on row `track`, when it is the row read.
    #[must_use]
    pub fn struck_on(&self, track: usize) -> Option<Struck> {
        self.newest.filter(|_| self.track == Some(track))
    }

    /// The notes, lowest first.
    pub fn pitches(&self) -> impl Iterator<Item = u8> + '_ {
        (0..128u8).filter(move |&p| self.notes & 1u128 << p != 0)
    }
}

/// When a note went down and for how long it was held, in seconds before
/// now: `held` is `None` while its key is still down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Struck {
    pub since: f64,
    pub held: Option<f64>,
}

/// How far back a note's release is still looked for: two bars of four.
const RELEASE_LOOK: i64 = 8 * phosphor_core::transport::Transport::PPQ;

/// The newest unmuted note of `clip` that has begun by song tick `tick`,
/// within the release's look back: when it went down, and whether it has
/// been let go. Seconds at the tempo there.
fn newest(nav: &NavState, clip: &crate::state::Clip, tick: i64) -> Option<Struck> {
    let at = clip.content_position(tick)?;
    let seconds = 60.0 / (nav.tempo.bpm_at(tick) * phosphor_core::transport::Transport::PPQ as f64);
    crate::state::note_order::with_order(nav, clip, |order| {
        let n = order.sounding_in(&clip.notes, at - RELEASE_LOOK, at + 1).map(|i| &clip.notes[i]).filter(|n| !n.muted).last()?;
        let ended = n.start_tick + n.duration_ticks <= at;
        Some(Struck { since: (at - n.start_tick) as f64 * seconds, held: ended.then_some(n.duration_ticks as f64 * seconds) })
    })
}

/// The row the readout reads: the cursor's, when it is an instrument;
/// otherwise the one the keys play; otherwise none.
fn reading_track(nav: &NavState) -> Option<usize> {
    let instrument = |t: &crate::state::TrackState| t.is_live() && !t.is_audio();
    if nav.current_track().is_some_and(instrument) {
        return Some(nav.track_cursor);
    }
    nav.tracks.iter().position(|t| instrument(t) && t.is_midi_target())
}

/// The chord three or more notes make, by the vocabulary's own naming
/// (see [`crate::chords::identify`]); two notes, or a shape with no name,
/// name nothing — a readout that guesses is worse than none.
fn chord_of(notes: u128) -> Option<String> {
    let classes = (0..128u32).filter(|&p| notes & 1u128 << p != 0).fold(0u16, |m, p| m | 1 << (p % 12));
    if classes.count_ones() < 3 {
        return None;
    }
    let mut held = [0u8; 128];
    let mut n = 0;
    for p in 0..128u8 {
        if notes & 1u128 << p != 0 {
            held[n] = p;
            n += 1;
        }
    }
    crate::chords::identify(&held[..n]).map(|c| c.name())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three notes of D minor seven's shape name the chord; two name
    /// nothing; a cluster with no name names nothing.
    #[test]
    fn chords_are_named_only_when_clean() {
        let bits = |ps: &[u8]| ps.iter().fold(0u128, |b, &p| b | 1u128 << p);
        assert_eq!(chord_of(bits(&[50, 53, 57, 60])).as_deref(), Some("Dm7"));
        assert_eq!(chord_of(bits(&[60, 64])), None);
        assert_eq!(chord_of(bits(&[60, 61, 62])), None);
    }
}
