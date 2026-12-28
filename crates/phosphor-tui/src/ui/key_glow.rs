//! The piano roll's keys lighting while their notes sound: in the track's
//! glow for what the clip is playing under the playhead, brighter in the
//! accent for the keys the player is holding — so what the fingers play
//! and what the clip plays are told apart at a glance — and, with a
//! wingman on the track, in the chord's cool colour for the keys another
//! track is sounding, the same notes an octave away tinted softly.
//!
//! Worked out once a frame into bitsets, a bit a note, and asked one bit
//! a row: the roll's rows never search the notes. The live lanes beside
//! the roll light their sounding notes from the same search.

use super::*;
use phosphor_app::state::Clip;

/// The notes lit this frame.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct KeyGlow {
    playing: u128,
    live: u128,
    /// The keys the wingman's source is sounding, as the keys to press.
    wingman: u128,
    /// The pitch classes of those, in every octave.
    tones: u16,
}

impl KeyGlow {
    /// What lights the keys of `clip` on `track` now: its notes under the
    /// playhead while the song plays, the held keys when the keys play
    /// this track, and what the wingman reads.
    pub(super) fn of(nav: &NavState, track: &TrackState, clip: Option<&Clip>, snap: &TransportSnapshot) -> Self {
        let mut glow = Self::default();
        // The open clip's notes under the playhead, found in start order —
        // the live lanes' search, so neither walks the clip — and only
        // while playing; the rows after it ask one bit each.
        if let Some(clip) = clip.filter(|_| snap.playing) {
            glow.playing = phosphor_app::state::note_order::sounding_bits(nav, clip, snap.position_ticks);
        }
        if track.is_midi_target() {
            glow.live = nav.live_keys.bits();
        }
        let view = nav.wingman.view();
        if view.lit {
            (glow.wingman, glow.tones) = (view.keys, view.classes);
        }
        glow
    }

    /// The key's colours when it is lit — its fill and its label — or
    /// `None` for a key at rest. The player's own notes come first: where
    /// one lands on a wingman's key, [`Self::agrees`] marks it.
    pub(super) fn colours(self, note: u8, tc: Color) -> Option<(Color, Color)> {
        let bit = 1u128 << (note & 0x7F);
        if self.live & bit != 0 {
            let accent = theme::glow().accent;
            Some((accent, theme::bg_val()))
        } else if self.playing & bit != 0 {
            Some((theme::clip_tint(tc, 75), theme::bg_val()))
        } else if self.wingman & bit != 0 {
            let key = theme::wingman_key();
            Some((key, theme::ink_on(key)))
        } else if self.tones & 1 << (note % 12) != 0 {
            let tone = theme::wingman_tone();
            Some((tone, theme::ink_on(tone)))
        } else {
            None
        }
    }

    /// Whether wingman keys are lit below `lo` and above `hi` — off the
    /// rows the roll shows, so the edge rows can say so.
    pub(super) fn beyond(self, lo: u8, hi: u8) -> (bool, bool) {
        let below = self.wingman & ((1u128 << (lo & 0x7F)) - 1) != 0;
        let above = hi < 127 && self.wingman >> (hi + 1) != 0;
        (below, above)
    }

    /// The mark on a key the player plays — held, or sounding from the
    /// clip — that agrees with the wingman's track: `●` on the very key it
    /// sounds, `○` on one of the chord's notes in another octave, as a
    /// bass plays the root two octaves under the chord. `None` elsewhere.
    pub(super) fn mark(self, note: u8) -> Option<&'static str> {
        let bit = 1u128 << (note & 0x7F);
        if (self.live | self.playing) & bit == 0 {
            None
        } else if self.wingman & bit != 0 {
            Some("\u{25CF}")
        } else if self.tones & 1 << (note % 12) != 0 {
            Some("\u{25CB}")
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

    /// The wingman's keys light in their own colour, their other octaves
    /// softly, and a held key on one of them agrees with it.
    #[test]
    fn the_wingmans_keys_light_in_their_own_colour() {
        let glow = KeyGlow { live: 1 << 57, wingman: 1 << 57 | 1 << 60, tones: 1 << 9 | 1, ..KeyGlow::default() };
        let tc = theme::track_color(0);
        assert_eq!(glow.colours(60, tc).map(|c| c.0), Some(theme::wingman_key()));
        assert_eq!(glow.colours(72, tc).map(|c| c.0), Some(theme::wingman_tone()), "another octave");
        assert_eq!(glow.colours(57, tc).map(|c| c.0), Some(theme::glow().accent), "the held key is the player's");
        assert_eq!(glow.mark(57), Some("\u{25CF}"), "the very key the chords sound");
        assert_eq!(glow.mark(60), None, "nothing is held there");
        // A bass two octaves under the chord's A: the softer mark.
        let bass = KeyGlow { live: 1 << 33, ..glow };
        assert_eq!(bass.mark(33), Some("\u{25CB}"), "an octave match was not marked");
        assert_eq!(KeyGlow { live: 1 << 34, ..glow }.mark(34), None, "a note out of the chord was marked");
        assert!(glow.colours(62, tc).is_none());
        assert_eq!(glow.beyond(58, 59), (true, true), "keys lit both sides of the rows shown");
        assert_eq!(glow.beyond(57, 60), (false, false));
        assert_eq!(glow.beyond(0, 127), (false, false));
    }
}
