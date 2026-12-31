//! What a track's notes are, and what may bend them.
//!
//! One question — are these notes pitches? — asked by everything that
//! moves notes by harmony: the chord track's follow, the chord device, the
//! chordulator. A drum kit's keys name sounds and a sampler's pads name
//! samples, so harmony on them plays the wrong sound; audio tracks and the
//! buses have no notes at all. The answer and its words live here so the
//! follow cell and the add menu refuse in the same breath.

use super::MidiFxType;
use crate::state::TrackState;

/// Why a track's notes are not pitches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unpitched {
    /// A group strip: its tracks play the notes.
    Group,
    /// An audio track or a bus: no notes at all.
    NoNotes,
    /// A Drum Rack: keys name drums.
    Drums,
    /// A sampler in pad mode: keys name pads.
    Pads,
}

impl TrackState {
    /// Why this track's notes are not pitches, or `None` when they are. A
    /// drum kit's keys name sounds, not pitches — bending a kick onto a
    /// chord tone would play the snare — and the same is true of a
    /// sampler's pads; audio and the buses have no notes at all. Chord
    /// follow and every harmony device ask this one question.
    #[must_use]
    pub fn unpitched(&self) -> Option<Unpitched> {
        use crate::state::InstrumentType;
        if self.is_group() {
            return Some(Unpitched::Group);
        }
        if self.is_bus() || self.is_audio() {
            return Some(Unpitched::NoNotes);
        }
        match self.instrument_type {
            Some(InstrumentType::DrumRack) => Some(Unpitched::Drums),
            Some(InstrumentType::Sampler)
                if self.sampler.as_ref().is_none_or(|s| s.mode == crate::sampler::MapMode::Pads) =>
            {
                Some(Unpitched::Pads)
            }
            _ => None,
        }
    }

    /// Why this track's notes cannot follow the chord track, in words, or
    /// `None` when they can.
    #[must_use]
    pub fn follow_refusal(&self) -> Option<&'static str> {
        Some(match self.unpitched()? {
            Unpitched::Group => "a group has no notes \u{00b7} follow its tracks",
            Unpitched::NoNotes => "only instrument tracks follow chords",
            Unpitched::Drums => "a Drum Rack plays drums by key \u{00b7} it never follows chords",
            Unpitched::Pads => "sampler pads never follow chords \u{00b7} keys mode (K) can",
        })
    }

    /// Whether any MIDI effect can go on this track: it has notes of its
    /// own. The add menu lists them only where this is so.
    #[must_use]
    pub fn takes_midi_fx(&self) -> bool {
        !matches!(self.unpitched(), Some(Unpitched::Group | Unpitched::NoNotes))
    }

    /// Why a MIDI effect of `fx_type` cannot go on this track, in words, or
    /// `None` when it can: no notes, no MIDI effect; notes that are not
    /// pitches, no device that harmonizes them.
    #[must_use]
    pub fn midi_fx_refusal(&self, fx_type: MidiFxType) -> Option<String> {
        let label = fx_type.label();
        if !self.takes_midi_fx() {
            return Some("midi effects need an instrument track".to_string());
        }
        match self.unpitched()? {
            Unpitched::Drums if fx_type.needs_pitches() => {
                Some(format!("{label} needs pitched notes \u{00b7} drums play by key"))
            }
            Unpitched::Pads if fx_type.needs_pitches() => {
                Some(format!("{label} needs pitches \u{00b7} sampler keys mode (K)"))
            }
            _ => None,
        }
    }

    /// Why one more MIDI effect of `fx_type` cannot join this track's rack
    /// as it stands, or `None`: the notes' reasons above, then the rack's
    /// own — one of each kind, and only so many that play.
    #[must_use]
    pub fn midi_fx_add_refusal(&self, fx_type: MidiFxType) -> Option<String> {
        if let Some(why) = self.midi_fx_refusal(fx_type) {
            return Some(why);
        }
        if self.mixer_id.is_none() {
            return Some("midi fx live on instrument tracks".to_string());
        }
        if self.midi_fx.iter().any(|s| s.fx_type == fx_type) {
            return Some(format!("this track already has a {}", fx_type.label()));
        }
        // The audio thread's rack holds the devices that play; the
        // wingman takes none of its room.
        let playing = self.midi_fx.iter().filter(|s| s.fx_type.in_signal_path()).count();
        (fx_type.in_signal_path() && playing >= phosphor_core::midi_fx::MAX_MIDI_FX_SLOTS)
            .then(|| "the midi rack is full".to_string())
    }

    /// Whether a live chordulator fits this track's notes: it listens to
    /// the left hand, so the chord track's follow stands aside rather than
    /// bend the same notes twice.
    #[must_use]
    pub fn chordulator_leads(&self) -> bool {
        self.midi_fx.iter().any(|fx| !fx.bypass && fx.fx_type == MidiFxType::Chordulator)
    }

    /// The follow mode the engine plays: the track's own, or off wherever
    /// following is refused or a chordulator leads — so a track whose
    /// instrument became a Drum Rack stops bending notes without anyone
    /// having to remember to.
    #[must_use]
    pub fn engine_follow(&self) -> phosphor_core::midi_fx::Follow {
        if self.follow_refusal().is_some() || self.chordulator_leads() {
            phosphor_core::midi_fx::Follow::Off
        } else {
            self.follow
        }
    }
}
