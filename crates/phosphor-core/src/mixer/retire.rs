//! What the mix is done with, on its way back to be dropped: the one door
//! every part of the mix retires through. Moved out of the mixer's own
//! file whole.

use super::*;

/// An instrument or effect the mix is done with, on its way back to the
/// thread that built it.
///
/// Freeing one is not the audio thread's work: a built-in's buffers are a
/// free the callback should not pay for, and a hosted plugin must be
/// deactivated and destroyed on the thread it lives on. So a replaced
/// instrument or sampler child, a removed track's instrument and inserts, a
/// removed or refused effect or MIDI effect, a recording a clip lets go of,
/// the lists a delivery came in and the maps and taps a newer one replaced
/// are posted on a channel the front end drains — allocation free, lock
/// free — and dropped there. With no channel, or a full one, they are dropped
/// where they are, as they always were.
///
/// A removed track travels by value, not boxed, for the reason
/// `MixerCommand` carries a built one by value: a box would be freed here.
#[allow(clippy::large_enum_variant)]
pub enum Retired {
    Instrument(Box<dyn Plugin + Send>),
    Effect(Box<dyn crate::fx::Effect>),
    /// A MIDI effect taken out of a track's rack, or one a full rack
    /// refused.
    MidiFx(Box<dyn crate::midi_fx::MidiEffect>),
    /// The recording a clip played before it was replaced or taken away:
    /// usually a refcount the front end also holds, but the last one is
    /// the free of the whole recording.
    ClipAudio(crate::clip::ClipAudio),
    /// What a sampler delivery came in, once the sampler has copied it
    /// into its own slots: a pad's layers, a pad's phrases, a whole range,
    /// an audition.
    Layers(Vec<phosphor_plugin::sample::PadLayer>),
    Phrases(Vec<phosphor_plugin::sample::PadPhrase>),
    Range(SamplerRange),
    Preview(phosphor_plugin::sample::PreviewLayer),
    /// A progression, copied into its MIDI effect.
    Chords(Vec<crate::midi_fx::UserChord>),
    /// A wavetable an instrument let go of: the last reference is the free
    /// of every level of every frame.
    Wavetable(Arc<phosphor_plugin::wavetable::Wavetable>),
    /// A modulation tap an instrument let go of, or never took.
    ModTap(Arc<phosphor_plugin::modtap::ModTap>),
    /// LFO curves an instrument let go of, or never took.
    Curves(Arc<[phosphor_plugin::curve::Curve]>),
    /// A track's automation lanes a newer list replaced: the last reference
    /// on a lane's points is the free of them.
    Envelopes(Arc<crate::envelope::Envelopes>),
    /// The tempo map or chord track a newer one replaced.
    TempoMap(Arc<TempoMap>),
    ChordMap(Arc<crate::chord_map::ChordMap>),
    /// A record tap a newer one replaced: the last handles on a ring are
    /// the free of the ring.
    Tap(crate::record_tap::RecordTap),
    /// An effect's tap a newer one replaced, or a closed panel let go of —
    /// boxed as an instrument hands a layer's back (`PartTap`).
    FxTap(phosphor_plugin::PartTap),
    /// A bus's or the master's handle a newer one replaced.
    Handle(Arc<TrackHandle>),
    /// A circle's chain a playground player is done with — see
    /// [`playground::LoopFx`].
    Chain(FxChain),
    /// A compensation plan, holding the delay lines it replaced.
    Compensation(Box<Compensation>),
    /// New delays for the lines as they are, once told.
    Retime(Box<compensation::Retime>),
    /// A removed track's delay line.
    DelayLine(compensation::DelayLine),
    /// The interface's input a newer one replaced — another device chosen
    /// on the setup card — or a capture of the computer's sound that
    /// stopped or moved to another app.
    Input(crate::audio_input::InputReceiver),
    /// Pad-tap buffers a newer pad key replaced. See [`pad_keys`].
    PadTaps(Box<PadTaps>),
    /// A clip taken off a track, its events and recording with it: a
    /// dense recorded clip's note list is a large free.
    Clip(crate::clip::MidiClip),
    /// A clip's events an edit replaced.
    Events(Vec<crate::clip::ClipEvent>),
    /// A removed track, whole: its instrument, inserts, buffers, record
    /// list and clips, the better part of a megabyte to free.
    Track(AudioTrack),
}

/// Hand `item` back down `to`, or drop it here when there is nowhere to
/// send it. It is told it is done with first, here on the audio thread,
/// where a hosted plugin's processing has to stop. The one door every part
/// of the mix retires through — the playground's chains too.
pub(crate) fn retire_to(to: Option<&Sender<Retired>>, mut item: Retired) {
    match &mut item {
        Retired::Instrument(instrument) => instrument.release(),
        Retired::Effect(effect) => effect.release(),
        Retired::Chain(chain) => chain.release(),
        // A removed track's instrument and inserts are told they are done
        // with here, as a replaced one is.
        Retired::Track(track) => {
            if let Some(instrument) = track.instrument.as_mut() {
                instrument.release();
            }
            track.chain.release();
            if let Some(channel) = track.channel.as_mut() {
                channel.release();
            }
        }
        Retired::Compensation(_)
        | Retired::Retime(_)
        | Retired::DelayLine(_)
        | Retired::PadTaps(_)
        | Retired::Clip(_)
        | Retired::Events(_)
        | Retired::MidiFx(_)
        | Retired::ClipAudio(_)
        | Retired::Layers(_)
        | Retired::Phrases(_)
        | Retired::Range(_)
        | Retired::Preview(_)
        | Retired::Chords(_)
        | Retired::Wavetable(_)
        | Retired::ModTap(_)
        | Retired::Curves(_)
        | Retired::TempoMap(_)
        | Retired::Envelopes(_)
        | Retired::ChordMap(_)
        | Retired::Tap(_)
        | Retired::FxTap(_)
        | Retired::Input(_)
        | Retired::Handle(_) => {}
    }
    if let Some(to) = to {
        // A full channel hands the item back, and it drops here — the
        // old behaviour, kept as the fallback rather than a block.
        let _ = to.try_send(item);
    }
}
