//! App methods: the vocoder's one-step setup. A vocoder put on a synth
//! track has nothing to sing into it, so it asks once — "add a voice track
//! on input 1? y/n" — and a yes adds an audio track under the synth,
//! armed on input 1, monitoring and muted, keyed to the vocoder: sing and
//! play, and the synth talks. Where a computer's own mic would hear its
//! own speakers, monitoring starts off, as on every new audio track, and
//! the words say to put on headphones and turn it on. An armed audio track already there is
//! offered first instead ("use Vocal 1 as the voice? y/n"), and left as it
//! is, unmuted.
//!
//! Either answer keeps the vocoder. A yes makes the vocoder and what it
//! set up one undo step, so one `u` takes back both.

use super::*;

use crate::state::undo::StateSlice;
use crate::state::FxType;
use phosphor_app::sidechain::KeyAt;
use phosphor_core::audio_input::InputChoice;
use phosphor_dsp::fx::vocoder::{role_of, Role};

/// The question a new vocoder is waiting on an answer to.
#[derive(Debug, Clone, Copy)]
pub(crate) struct VoiceOffer {
    /// The synth's track and the vocoder's slot on it. The question takes
    /// every key while it is up, so neither moves before the answer.
    at: KeyAt,
    /// The armed audio track offered as the voice, when there is one.
    existing: Option<usize>,
}

impl App {
    /// After a vocoder lands in `slot` on the track under the cursor: on a
    /// synth's track, waiting for a voice, ask for one.
    pub(crate) fn offer_voice_track(&mut self, slot: usize) {
        let at = KeyAt { track: self.nav.track_cursor, slot };
        let Some(track) = self.nav.tracks.get(at.track).filter(|t| t.kind == TrackKind::Instrument) else { return };
        let Some(fx) = track.fx_chain.get(slot).filter(|fx| fx.fx_type == FxType::Vocoder) else { return };
        if role_of(&fx.params) != Role::Key || fx.key.source.is_some() {
            return;
        }
        // An audio track already armed and monitoring a mic is the voice
        // the player has: offered first, as a DAW offers the input already
        // in use. One not monitoring would key the vocoder with silence.
        let existing = self
            .nav
            .tracks
            .iter()
            .position(|t| t.kind == TrackKind::Audio && t.armed && t.monitor && t.mixer_id.is_some() && t.frozen.is_none());
        let question = match existing {
            Some(i) => {
                let name = phosphor_app::state::elide_right(&self.nav.tracks[i].name, 16);
                format!("use '{name}' as the voice?  y/n")
            }
            None => "add a voice track on input 1?  y/n".to_string(),
        };
        self.voice_offer = Some(VoiceOffer { at, existing });
        self.nav.confirm_modal.show(ConfirmKind::VoiceTrack, &question);
    }

    /// No: the vocoder stays, waiting for a voice, and says how to give it
    /// one.
    pub(crate) fn decline_voice_offer(&mut self) {
        if self.voice_offer.take().is_some() {
            self.flash("no voice yet \u{b7} enter on voice picks one");
        }
    }

    /// Yes: the voice keyed to the vocoder, with the vocoder's own step
    /// grown to hold it.
    pub(crate) fn accept_voice_offer(&mut self) {
        let Some(VoiceOffer { at, existing }) = self.voice_offer.take() else { return };
        let fx_scope = crate::state::undo::UndoScope::TrackFx { track_idx: at.track };
        match existing.and_then(|i| Some((i, self.nav.tracks.get(i)?.mixer_id?))) {
            Some((index, id)) => {
                let before = self
                    .nav
                    .reclaim_newest_step("add effect")
                    .unwrap_or_else(|| StateSlice::capture(&self.nav, fx_scope));
                self.write_key_source(at, Some(id), None);
                let after = StateSlice::capture(&self.nav, fx_scope);
                self.nav.push_undo_step(before, after, "add vocoder");
                let name = phosphor_app::state::elide_right(&self.nav.tracks[index].name, 12);
                self.flash(format!("{name} is the voice \u{b7} mute it to hear only the vocoder"));
            }
            None => self.add_voice_track(at),
        }
    }

    /// A new audio track under the synth, on input 1, armed, monitoring —
    /// the vocoder hears what the track hears — and muted, so the dry voice
    /// stays out of the mix; keyed to the vocoder at `at`.
    fn add_voice_track(&mut self, at: KeyAt) {
        let fx_scope = crate::state::undo::UndoScope::TrackFx { track_idx: at.track };
        let before = self.nav.reclaim_newest_step("add effect").unwrap_or_else(|| StateSlice::capture(&self.nav, fx_scope));
        // Where the player was looking: the chain or the synth beside the
        // vocoder's panel, kept through the new track's arrival.
        let side = self.nav.clip_view.fx_panel_tab;
        let landing = self.nav.new_track_landing();
        // Made as any new audio track is — monitoring off where a
        // computer's own mic would hear its speakers, and said so: the
        // vocoder hears the voice only while the track is monitoring.
        let (voice, heard) = self.new_audio_track(landing);
        let name = self.voice_name();
        let Some(track) = self.nav.tracks.get_mut(voice) else { return };
        track.name = name;
        track.input = InputChoice::One;
        track.muted = true;
        track.sync_to_audio();
        let (id, made) = (track.mixer_id, Box::new(track.clone()));
        // Back on the synth, its vocoder's panel still open.
        self.nav.track_cursor = at.track;
        self.nav.show_current_track_controls();
        self.open_fx_panel(at.slot);
        self.nav.clip_view.fx_panel_tab = side;
        self.write_key_source(at, id, None);
        // Undone, the voice goes and then the vocoder; redone, the vocoder
        // comes back keyed to the voice's name and the voice comes back
        // under it, the key found again by that name.
        self.nav.push_undo_step(
            StateSlice::Group(vec![StateSlice::Track { track_idx: voice, track: None }, before]),
            StateSlice::Group(vec![StateSlice::capture(&self.nav, fx_scope), StateSlice::Track { track_idx: voice, track: Some(made) }]),
            "add vocoder",
        );
        self.say_audio_track(heard, "sing into input 1 and play \u{b7} use headphones");
    }

    /// `voice`, or `voice 2` and on when the song has one: a key is found
    /// again by its track's name, so the name is the song's only one.
    fn voice_name(&self) -> String {
        let taken = |name: &str| self.nav.tracks.iter().any(|t| t.name == name);
        (1..).map(|n| if n == 1 { "voice".to_string() } else { format!("voice {n}") }).find(|name| !taken(name)).unwrap_or_default()
    }
}
