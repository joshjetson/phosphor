//! What the browser's card says about the thing under the cursor: a few
//! words for its row, one sentence of character, tags, how many voices it
//! plays, and what it is good for.
//!
//! Words only. The numbers on the card — patch counts, patch names — are
//! read from the instruments themselves (see [`super::catalog`]); the
//! voice counts here are the instrument table in `docs/instruments.md`.

use crate::state::InstrumentType;

use super::catalog::Pick;

/// The card's words for one thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    /// A few words for its row in the list.
    pub line: &'static str,
    /// One sentence of character.
    pub sentence: &'static str,
    pub tags: &'static [&'static str],
    /// How many notes it plays at once, in words: `6 voices · poly`.
    pub voices: &'static str,
    pub good_for: &'static str,
}

const fn card(
    line: &'static str,
    sentence: &'static str,
    tags: &'static [&'static str],
    voices: &'static str,
    good_for: &'static str,
) -> Card {
    Card { line, sentence, tags, voices, good_for }
}

/// The card for an instrument, a track kind or a kit. A plugin's words are
/// the plugin's own and are read where it is drawn.
#[must_use]
pub fn card_for(pick: Pick) -> Card {
    match pick {
        Pick::AudioTrack => card(
            "voice, guitar, mic",
            "A track that records what comes in from your audio interface.",
            &["record", "voice", "guitar"],
            "takes stack on one clip",
            "singing, a guitar or bass through an interface, anything with a mic in front of it",
        ),
        Pick::Group => card(
            "a folder the tracks play into",
            "Gathers the selected tracks into one strip with its own fader, effects and sends.",
            &["mix", "bus", "fold"],
            "sums its tracks",
            "one fader for a drum kit's parts, one reverb on all the vocals, a tidy song",
        ),
        Pick::Return => card(
            "a reverb or delay to share",
            "A strip every track can send some of its sound to, with its own effects.",
            &["send", "reverb", "delay", "aux"],
            "up to eight",
            "one reverb for the whole song, a delay throw, parallel compression",
        ),
        Pick::Sound { instrument: InstrumentType::DrumRack, patch: Some(slot) } => kit_card(slot),
        Pick::Sound { instrument, .. } => instrument_card(instrument),
    }
}

fn instrument_card(instrument: InstrumentType) -> Card {
    use InstrumentType as I;
    match instrument {
        I::Juno60 => card(
            "one DCO, lush BBD chorus",
            "One oscillator a voice, a smooth 24 dB filter and the BBD chorus that made the early 80s shimmer.",
            &["warm", "pads", "strings", "brass", "chorus"],
            "6 voices \u{b7} poly",
            "lush pads, string machines, soft brass stabs, chords that sit behind a vocal",
        ),
        I::Juno106 => card(
            "one DCO, bass boost, chorus",
            "The Juno with a digital brain: snappy envelopes, a bass-boosting high-pass, portamento and a hidden unison.",
            &["bass", "stabs", "pads", "unison", "chorus"],
            "6 voices \u{b7} poly or unison",
            "house and synth-pop bass, organ stabs, bright plucks, unison leads",
        ),
        I::Jupiter8 => card(
            "two VCOs, big and bright",
            "Two oscillators a voice, cross-mod and sync, and a filter that opens into a huge, bright poly sound.",
            &["big", "brass", "leads", "sync"],
            "8 voices \u{b7} poly",
            "anthemic brass, sync leads, wide pads, 80s pop chords",
        ),
        I::Prophet6 => card(
            "poly mod, gritty filters",
            "Six analog voices with poly mod, a resonant high-pass and low-pass in series, and a little grit.",
            &["analog", "poly mod", "keys", "leads"],
            "6 voices \u{b7} poly",
            "modern analog keys, plucks that bite, evolving poly-mod textures",
        ),
        I::Teo5 => card(
            "SEM morphing filter",
            "Five voices through the SEM filter, which morphs from low pass through notch to high pass.",
            &["SEM", "morph", "pads", "bass"],
            "5 voices \u{b7} poly",
            "vocal, moving pads, funky bass, sounds that change as the filter turns",
        ),
        I::Odyssey => card(
            "duophonic, 3 filter types",
            "Two oscillators that can play two notes, sample and hold, and all three filter revisions.",
            &["duo", "leads", "S&H", "ring mod"],
            "2 voices \u{b7} duophonic",
            "screaming leads, acid lines, sample-and-hold bleeps, ring-mod bells",
        ),
        I::LittlePhatty => card(
            "Moog ladder bass and leads",
            "One voice, oscillators that morph from triangle to pulse, and a Moog ladder with overload.",
            &["mono", "bass", "leads", "ladder"],
            "1 voice \u{b7} mono",
            "fat bass lines, singing mono leads, glide between notes",
        ),
        I::DX7 => card(
            "6-operator FM, glassy",
            "Six sine operators bending each other: glassy keys, hard bass, bells and plucks no filter can make.",
            &["FM", "e-piano", "bass", "bells"],
            "16 voices \u{b7} poly",
            "the classic electric piano, 80s slap and synth bass, bells, marimbas, metallic plucks",
        ),
        I::Rhodes => card(
            "tine electric piano",
            "A tine and tonebar struck by a hammer and heard through a magnetic pickup, modelled.",
            &["keys", "e-piano", "soul", "warm"],
            "16 voices \u{b7} poly",
            "neo-soul chords, ballads, jazz voicings, a warm bed under a vocal",
        ),
        I::B3 => card(
            "tonewheels, drawbars, Leslie",
            "91 tonewheels on their own gears, nine drawbars a manual, percussion, scanner vibrato and a spinning Leslie.",
            &["organ", "drawbars", "Leslie", "gospel", "jazz"],
            "full polyphony \u{b7} 2 manuals + pedals",
            "jazz and gospel organ, soul comping, rock grind, church swells, the Leslie speeding up",
        ),
        I::Cs80 => card(
            "two synths on every key",
            "Eight voices, each two complete synthesizers, with a ribbon that bends from where you touch and touch on every key.",
            &["analog", "poly", "brass", "aftertouch", "ribbon"],
            "8 voices \u{b7} 2 channels",
            "swelling brass, expressive pads, ribbon-bent leads, pressing harder after the strike",
        ),
        I::Wavetable => card(
            "sweeping tables, fat unison",
            "An oscillator sweeping through tables of single cycles, stacked sixteen voices deep, with a sub, noise, a filter and a matrix where anything moves anything.",
            &["wavetable", "unison", "supersaw", "bass", "modern"],
            "16 voices \u{b7} poly or mono",
            "supersaws, reese and growl bass, evolving pads, modern leads and plucks",
        ),
        I::Synth => card(
            "16 waves, the all-rounder",
            "Four oscillators over sixteen wavetables, a ladder filter and a mod matrix: Phosphor's own.",
            &["wavetable", "vector", "pads", "bass", "drums"],
            "8 voices \u{b7} poly",
            "anything at all: pads, bass, leads, keys and even drum patches",
        ),
        I::Sampler => card(
            "a sound on every key",
            "88 pads, one per piano key, eight sounds stacked on each; load sounds, chop loops, resample.",
            &["samples", "chop", "pads", "keys"],
            "64 voices",
            "your own sounds, chopped breaks, one-shots across the keys, a kit of your own",
        ),
        I::Sequencer => card(
            "steps driving any instrument",
            "A step grid in front of an instrument: hits, accents, chance and pattern slots.",
            &["steps", "patterns", "drums"],
            "drives one instrument",
            "drum patterns, acid lines, anything you would rather program than play",
        ),
        I::DrumRack => card(
            "19 kits",
            "Drum machines rebuilt from their circuits, and kits of produced one-shots.",
            &["drums"],
            "64 voices",
            "beats of every era",
        ),
        I::External => card(
            "your hardware synth on MIDI",
            "A track that plays a synth or drum machine on a MIDI port: pick the port and channel, and its notes go out.",
            &["midi", "hardware", "external", "out"],
            "the synth's own",
            "a Juno, a Prophet, a TR-8 or a groovebox played from your clips and arps",
        ),
        I::Dream => card(
            "favourites split and layered",
            "Your favourite sounds from every synth, split and layered across the keyboard. Banks of patches, the same in every song on this computer. Plays your hardware synths too.",
            &["live", "split", "layer", "keyboard", "hardware"],
            "four layers a patch",
            "a bass in the left hand and a lead in the right, stacked pads, one keyboard for every synth on stage",
        ),
        I::Plugin(_) => card("", "", &[], "", ""),
    }
}

fn kit_card(slot: usize) -> Card {
    const DRUM: &str = "64 voices";
    match phosphor_dsp::drum_rack::KIT_LABELS.get(slot).copied().unwrap_or("") {
        "808" => card("the bridged-T boom", "Rebuilt on the service-notes circuit values: the 808 kick, snare and metal.", &["808", "analog", "hip hop"], DRUM, "trap, hip hop, electro, booming kicks"),
        "909" => card("analog drums, sampled hats", "Analog kick, snare and toms, with the hats and cymbals as 6-bit samples.", &["909", "house", "techno"], DRUM, "house, techno, four on the floor"),
        "707" => card("PCM punch", "A sampled machine heard through its analog envelopes.", &["707", "PCM", "80s"], DRUM, "80s pop, freestyle, early house"),
        "606" => card("small and snappy", "Seven analog voices from the service-notes values.", &["606", "analog", "acid"], DRUM, "acid, minimal, tight hats"),
        "777" => card("808/909 bass, FM extras", "An 808 and 909 bottom end with FM, ring-mod and folded sounds on top.", &["hybrid", "FM", "weird"], DRUM, "experimental beats, glitch, sound design"),
        "tsty-1" => card("warm, tape-saturated", "Warm vintage drums with a reel-to-reel character.", &["tape", "warm", "vintage"], DRUM, "lo-fi, soul, warm grooves"),
        "tsty-2" => card("acoustic modal", "Drum heads modelled as vibrating membranes.", &["acoustic", "modal"], DRUM, "organic, acoustic-sounding kits"),
        "tsty-3" => card("88 distinct sounds", "Every note a different piece of synthesis.", &["88 sounds", "variety"], DRUM, "finding the one odd sound a beat needs"),
        "tsty-4" => card("long hats and snares", "Hats and snares with long decays, many synthesis methods.", &["hats", "snares", "long"], DRUM, "open, airy grooves"),
        "tsty-5" => card("resonator kit", "An impulse into tuned band-pass filters, wire-coupled snares.", &["resonant", "tuned"], DRUM, "tuned percussion, melodic drums"),
        "linn" => card("the LinnDrum", "Fifteen recordings through a companded 8-bit converter.", &["Linn", "80s", "PCM"], DRUM, "80s pop, funk, Prince"),
        "dmx" => card("the DMX", "Eleven recordings, companded 8-bit, a pitch trimmer per card.", &["DMX", "80s", "hip hop"], DRUM, "early hip hop, electro, new wave"),
        "sds-v" => card("the analog hexagons", "Five analog modules: a triangle VCO, noise and a click through a 4-pole filter.", &["Simmons", "toms", "80s"], DRUM, "big 80s toms, synth drums"),
        "727" => card("Latin percussion", "The 707's converter with congas, bongos, timbales and more.", &["latin", "percussion"], DRUM, "percussion layers, Latin grooves"),
        "cr-78" => card("pre-808 Roland", "Gentle analog drums and the metallic beat.", &["CR-78", "vintage", "soft"], DRUM, "soft, retro rhythm-box grooves"),
        "basement" => card("dusty boom bap", "Dusty, boom bap drums through a modelled SP-1200: 12-bit, 26 kHz.", &["boom bap", "SP-1200", "dusty"], DRUM, "boom bap, golden-era hip hop"),
        "platinum" => card("2000s hip hop and R&B", "Eighty-eight produced, mastered one-shots across the keys.", &["hip hop", "R&B", "produced"], DRUM, "2000s hip hop and R&B, polished beats"),
        "backline" => card("808s and percussion", "Platinum Era's companion: 808s, toms, hand percussion and cymbals.", &["808", "percussion", "cymbals"], DRUM, "808 lines and the percussion around a beat"),
        "lofi" => card("dusty, warm, laid-back", "Forty-seven worn drums: knocking kicks, dark snares, found sounds.", &["lo-fi", "dusty", "warm"], DRUM, "lo-fi hip hop, chill beats"),
        _ => instrument_card(InstrumentType::DrumRack),
    }
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{family_picks, Family};
    use super::*;

    /// Everything in the browser has words, and every row's few words fit
    /// the column they are drawn in.
    #[test]
    fn everything_has_a_card() {
        for family in Family::ALL {
            for pick in family_picks(family) {
                let c = card_for(pick);
                assert!(!c.sentence.is_empty() && !c.line.is_empty(), "{pick:?}");
                assert!(c.line.chars().count() <= 30, "{pick:?}: {}", c.line);
                assert!(!c.tags.is_empty(), "{pick:?}");
            }
        }
    }
}
