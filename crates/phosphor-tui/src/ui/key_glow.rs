//! The piano roll's keys lighting while their notes sound: in the track's
//! glow for what the clip is playing under the playhead, brighter in the
//! accent for the keys the player is holding — so what the fingers play
//! and what the clip plays are told apart at a glance.
//!
//! Worked out once a frame into two bitsets, a bit a note, and asked one
//! bit a row: the roll's rows never search the notes. The live lanes
//! beside the roll light their sounding notes from the same search.

use super::*;
use phosphor_app::state::Clip;

/// The notes lit this frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct KeyGlow {
    playing: u128,
    live: u128,
}

impl KeyGlow {
    /// What lights the keys of `clip` on `track` now: its notes under the
    /// playhead while the song plays, and the held keys when the keys play
    /// this track.
    pub(super) fn of(nav: &NavState, track: &TrackState, clip: Option<&Clip>, snap: &TransportSnapshot) -> Self {
        let mut glow = Self::default();
        // The open clip's notes under the playhead, found in start order —
        // the live lanes' search, so neither walks the clip — and only
        // while playing; the rows after it ask one bit each.
        if let Some((clip, at)) = clip.filter(|_| snap.playing).and_then(|c| c.content_position(snap.position_ticks).map(|at| (c, at))) {
            super::note_lanes::with_order(nav, clip, |order| {
                for n in order.sounding_in(&clip.notes, at, at + 1).map(|i| &clip.notes[i]).filter(|n| !n.muted) {
                    glow.playing |= 1u128 << (n.note & 0x7F);
                }
            });
        }
        if track.is_midi_target() {
            glow.live = nav.live_keys.bits();
        }
        glow
    }

    /// The key's colours when it is lit — its fill and its label — or
    /// `None` for a key at rest.
    pub(super) fn colours(self, note: u8, tc: Color) -> Option<(Color, Color)> {
        let bit = 1u128 << (note & 0x7F);
        if self.live & bit != 0 {
            let accent = theme::glow().accent;
            Some((accent, theme::bg_val()))
        } else if self.playing & bit != 0 {
            Some((theme::clip_tint(tc, 75), theme::bg_val()))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_chords::tests::{app_with, clip_of};

    /// A key the player holds lights in the accent on the roll of the track
    /// the keys play; the clip's notes light only while the song plays.
    #[test]
    fn held_keys_and_playing_notes_light_the_roll() {
        let (mut app, ti) = app_with(InstrumentType::Synth);
        clip_of(&mut app, ti, &[62]);
        app.nav.live_keys.set(60, true);
        let tc = theme::track_color(0);
        let glow = |app: &crate::app::App| {
            let track = &app.nav.tracks[ti];
            KeyGlow::of(&app.nav, track, track.clips.first(), &app.engine.transport.snapshot())
        };
        let still = glow(&app);
        assert!(still.colours(62, tc).is_none(), "a stopped song lit its notes");
        assert_eq!(still.colours(60, tc).map(|c| c.0), Some(theme::glow().accent));
        app.engine.transport.play();
        assert!(glow(&app).colours(62, tc).is_some(), "the playing note did not light");
    }
}
