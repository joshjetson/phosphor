//! What a frozen track's sidechain keys sounded like when it was frozen.
//!
//! A vocoder keyed to a voice, a compressor ducking to a kick: the key is
//! in the frozen audio, so moving the voice's clip changes what the song
//! should play as surely as changing the synth's own notes would. The
//! key tracks are not the frozen track — editing them asks nothing — so
//! their sound is kept as a print: a number taken over everything that
//! makes a key track's sound before its inserts (where a key is tapped),
//! saved with the song. When the print the song makes now is not the one
//! the audio was rendered with, the audio is out of date and the track
//! plays live until it is frozen again, as it does when the tempo changes.
//!
//! A key track that is itself frozen and in date keys nothing — the engine
//! keys the strip off its own sound then (see [`super::stem`]) — so all
//! the print holds of it is that; once its own audio goes out of date it
//! plays live and keys again, which changes the print of every track keyed
//! to it. [`refresh`] settles that chain.
//!
//! The print is FNV-1a over little-endian bytes and plain text, so the
//! same song gives the same number on every machine and every run.

use std::fmt::Write as _;

use phosphor_core::chord_map::ChordMap;
use phosphor_core::tempo_map::TempoMap;

use crate::state::TrackState;

/// An FNV-1a hash, fed bytes, numbers and text.
struct Print(u64);

impl Print {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;

    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(Self::PRIME);
        }
    }

    fn int(&mut self, n: i64) {
        self.bytes(&n.to_le_bytes());
    }

    fn float(&mut self, x: f64) {
        self.bytes(&x.to_bits().to_le_bytes());
    }

    /// Anything with a `Debug` form, written straight in: the forms of
    /// notes, events, fades and enums are plain fields.
    fn debug(&mut self, value: &impl std::fmt::Debug) {
        let _ = write!(self, "{value:?}");
        self.bytes(&[0]);
    }

    /// Anything with a saved form, as the session writes it.
    fn saved(&mut self, value: &impl serde::Serialize) {
        let _ = serde_json::to_writer(Writer(self), value);
        self.bytes(&[0]);
    }
}

impl std::fmt::Write for Print {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.bytes(s.as_bytes());
        Ok(())
    }
}

struct Writer<'a>(&'a mut Print);

impl std::io::Write for Writer<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.bytes(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The print of the keys of the track at `index`, as the song is now —
/// `None` for a track that keys off nothing, which then has nothing to go
/// out of date with.
#[must_use]
pub fn print(tracks: &[TrackState], index: usize, (map, chords): (&TempoMap, &ChordMap)) -> Option<u64> {
    let track = tracks.get(index)?;
    let sources = crate::sidechain::sources_of(track);
    if sources.is_empty() {
        return None;
    }
    let mut print = Print(Print::OFFSET);
    // Each key in the slots' order, never by its mixer id, which a song
    // opened again need not give it.
    for id in sources {
        match tracks.iter().find(|t| t.mixer_id == Some(id)) {
            None => print.bytes(b"gone"),
            Some(key) if key.frozen.as_ref().is_some_and(|f| f.audio_for(map, chords).is_ok()) => print.bytes(b"frozen"),
            Some(key) => sound(&mut print, key, chords),
        }
    }
    Some(print.0)
}

/// Everything that makes `track`'s sound before its inserts: its clips,
/// its instrument and its patch, its MIDI effects, its sampler, how it
/// follows the chords (and the chords, when it does), and the lanes and
/// LFOs on its instrument. The strip — fader, pan, mute, inserts — comes
/// after the key is tapped, and is left out.
fn sound(print: &mut Print, track: &TrackState, chords: &ChordMap) {
    print.debug(&track.instrument_type);
    for &value in &track.synth_params {
        print.float(f64::from(value));
    }
    print.saved(&crate::session::midi_fx_to_session(&track.midi_fx));
    if let Some(sampler) = track.sampler.as_deref() {
        samples(print, crate::sampler::session::SessionSampler::from_state(sampler));
    }
    // A drum rack's own kit, its sounds as a sampler's are.
    if let Some(kit) = track.user_kit() {
        print.bytes(kit.name.as_bytes());
        samples(print, crate::kits::SessionKit::from_kit(kit).sampler);
    }
    // A step sequencer's patterns and chain, in the session's form, less
    // where the screen's cursor is and which pattern is playing this
    // moment: moving either is no edit.
    if let Some(sequencer) = track.sequencer.as_deref() {
        let instrument = track.instrument_type.unwrap_or(crate::sequencer::DEFAULT_CHILD);
        let mut saved = crate::sequencer::SessionSequencer::from_state(sequencer, instrument, &track.synth_params);
        (saved.selected, saved.live, saved.lane, saved.step) = (0, 0, 0, 0);
        print.saved(&saved);
    }
    // A wavetable synth's own tables and its drawn LFO curves.
    print.saved(&crate::wavetable::saved::saved_tables(track));
    if let Some(curves) = track.drawn_curves() {
        print.saved(&crate::wavetable::saved::SavedCurves::from_curves(curves));
    }
    // A plugin's state is not printed: a plugin may write its state afresh
    // — a timestamp, a counter, its own window's size — each time it is
    // read, with nothing heard changing, and every key on a plugin would
    // put its frozen tracks out of date for nothing. Its controls are the
    // track's own synth params, printed above.
    print.debug(&track.follow);
    if track.hears_chords() {
        print.debug(chords);
    }
    for lane in track.automation.iter().filter(|lane| !lane.param.is_strip()) {
        print.debug(&lane.param);
        print.debug(&lane.points);
    }
    print.saved(&crate::lfo::session::to_session(track));
    for clip in &track.clips {
        print.int(clip.start_tick);
        print.int(clip.length_ticks);
        print.debug(&clip.loop_ticks);
        // The groove, when there is one, so a swing turned on the key puts
        // its frozen tracks out of date; none prints nothing, as a print
        // saved before grooves read.
        if let Some(groove) = &clip.groove {
            print.debug(groove);
        }
        print.debug(&clip.notes);
        print.debug(&clip.controls);
        if let Some(audio) = &clip.audio {
            print.int(audio.trim);
            print.float(f64::from(audio.gain));
            print.debug(&audio.sync);
            print.debug(&audio.bpm);
            print.debug(&audio.fades);
            // The take that plays, by its file's name and its shape — not
            // its folder, which a Save As moves, nor its samples, which a
            // file at another depth reads back a hair apart.
            if let Some(take) = audio.takes.get(audio.active) {
                print.int(take.skip);
                print.debug(&take.path.file_name());
                match &take.pcm {
                    Some(pcm) => {
                        print.int(pcm.data.len() as i64);
                        print.int(i64::from(pcm.channels));
                        print.float(f64::from(pcm.sample_rate));
                    }
                    None => print.bytes(b"missing"),
                }
            }
        }
    }
}

/// A sampler's or a kit's sounds as the session saves them, each sample
/// by its file's name: a Save As moves the files into the new song's
/// folder, which changes nothing anyone hears.
fn samples(print: &mut Print, mut saved: crate::sampler::session::SessionSampler) {
    let pads = saved.pads.iter_mut().chain(saved.zones.iter_mut().map(|zone| &mut zone.pad));
    for layer in pads.flat_map(|pad| pad.layers.iter_mut()) {
        let name = layer.path.rsplit(['/', '\\']).next().unwrap_or_default().to_string();
        layer.path = name;
    }
    print.saved(&saved);
}

/// Mark every frozen track whose keys sound other than they did when it
/// was frozen. Answers whether any mark changed.
///
/// A key track's own freeze going out of date changes the prints keyed
/// to it, so the marks are worked out afresh each time: every one starts
/// in date, and a pass marks those whose prints differ, until a pass marks
/// none. Marks only ever go one way inside it, so it ends within one pass
/// per frozen track and comes out the same whatever it found — two frozen
/// tracks keyed to each other included, which then both play live rather
/// than taking turns.
pub fn refresh(tracks: &mut [TrackState], (map, chords): (&TempoMap, &ChordMap)) -> bool {
    let keyed: Vec<usize> = (0..tracks.len())
        .filter(|&i| tracks[i].frozen.as_ref().is_some_and(|f| f.keys.is_some()))
        .collect();
    if keyed.is_empty() {
        return false;
    }
    let was: Vec<bool> = keyed.iter().map(|&i| tracks[i].frozen.as_ref().is_some_and(|f| f.keys_changed)).collect();
    for &i in &keyed {
        if let Some(frozen) = tracks[i].frozen.as_mut() {
            frozen.keys_changed = false;
        }
    }
    loop {
        let mut marked = false;
        for &i in &keyed {
            if tracks[i].frozen.as_ref().is_some_and(|f| f.keys_changed) {
                continue;
            }
            let now = print(tracks, i, (map, chords));
            let Some(frozen) = tracks[i].frozen.as_mut() else { continue };
            if frozen.keys != now {
                frozen.keys_changed = true;
                marked = true;
            }
        }
        if !marked {
            break;
        }
    }
    keyed.iter().zip(was).any(|(&i, was)| tracks[i].frozen.as_ref().is_some_and(|f| f.keys_changed != was))
}
