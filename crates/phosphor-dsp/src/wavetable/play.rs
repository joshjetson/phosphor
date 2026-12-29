//! What the instrument does with what is played: each MIDI event turned into
//! a key struck or let go, a voice's or the channel's pressure, the bend,
//! the wheel and the pedal.

use phosphor_plugin::MidiEvent;

use super::alloc::{Playing, Strike, VoiceMode};
use super::curves;
use super::panel::{on, MAX_POLY, P_GLIDE, P_GLIDE_MODE, P_POLY, P_VOICE_MODE, VOICE_MODES};
use super::voice::Voice;
use super::WavetableSynth;
use crate::midi::pitch_bend;
use crate::switch::selector;

impl WavetableSynth {
    /// How the panel says notes are to be played: how many at once, in
    /// what mode, and their glide.
    fn playing(&self) -> Playing {
        let p = &self.params;
        Playing {
            poly: selector(p[P_POLY], MAX_POLY) + 1,
            mode: VoiceMode::ALL[selector(p[P_VOICE_MODE], VOICE_MODES)],
            glide: curves::glide_seconds(p[P_GLIDE]),
            glide_legato: on(p[P_GLIDE_MODE]),
        }
    }

    /// One event, `offset` samples into the block.
    pub(super) fn handle(&mut self, event: &MidiEvent, offset: usize) {
        let playing = self.playing();
        let level = |value: u8| f32::from(value) / 127.0;
        match (event.status & 0xF0, event.data1, event.data2) {
            (0x90, note, velocity) if velocity > 0 => {
                let (index, strike) = self.assigner.note_on(&self.voices, note, f64::from(velocity) / 127.0, &playing);
                self.strike(index, strike, offset);
            }
            (status @ (0x80 | 0x90), note, velocity) => {
                let sounding = self.assigner.voice_of(note);
                match self.assigner.note_off(&mut self.voices, note, &playing) {
                    // A held key taken back up in mono: the voice plays on.
                    Some((index, strike)) => self.strike(index, strike, offset),
                    // Let go: how hard, for the release-velocity source. A
                    // note-on at nothing has no such speed, and reads as
                    // the middle, as MIDI has it.
                    None => {
                        if let Some(index) = sounding {
                            self.voices[index].release_velocity = level(if status == 0x80 { velocity } else { 64 });
                        }
                    }
                }
            }
            (0xA0, note, value) => {
                if let Some(index) = self.assigner.voice_of(note) {
                    self.voices[index].pressure = Some(level(value));
                }
            }
            (0xD0, value, _) => self.pressure = level(value),
            (0xE0, _, _) => self.lever = pitch_bend(event) as f32,
            (0xB0, 1, value) => self.wheel = level(value),
            (0xB0, 64, value) => self.assigner.pedal(&mut self.voices, value >= 64),
            (0xB0, 120, _) => self.kill_all(),
            (0xB0, 123, _) => self.assigner.release_all(&mut self.voices),
            _ => {}
        }
    }

    /// A key reaches voice `index`: its note set up and its first tick run
    /// at once, for the rest of this tick.
    fn strike(&mut self, index: usize, strike: Strike, offset: usize) {
        self.serial += 1;
        let serial = self.serial;
        let samples = self.until_tick;
        let (ctx, voices, _) = self.split(offset);
        let voice = &mut voices[index];
        let fresh = voice.is_idle();
        voice.begin(&ctx, strike, serial, fresh);
        voice.control(&ctx, samples, fresh);
    }

    /// Every voice silent at once, and none held.
    pub(super) fn kill_all(&mut self) {
        self.assigner.reset();
        self.voices.iter_mut().for_each(Voice::kill);
        // All sound off is silence at once, the coupling's settling too.
        self.coupling.reset();
    }
}
