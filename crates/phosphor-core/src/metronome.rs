//! Metronome — click track that follows the transport and the song's map.
//!
//! Generates short percussive pops. Beat 1 of each bar is a higher-pitched
//! pop, other clicks are lower. Sounds similar to an MPC 2000xl click.
//! Which beats click, and where the bars begin, is the tempo map's to say
//! (see [`crate::tempo_map::Signature::clicks`]): every beat in 4/4 or 3/4,
//! the groups in 6/8 or 7/8.
//!
//! The metronome is mixed directly into the master output by the mixer.

use crate::tempo_map::{beat_in_bar, Beat, Signature, TempoMap};
use crate::transport::Transport;

/// Metronome click generator. Runs on the audio thread.
pub struct Metronome {
    sample_rate: f64,
    click_phase: f64,
    is_downbeat: bool,
    clicking: bool,
    /// The practice click's last beat index (to avoid double-triggering).
    last_beat: i64,
    /// The song beat the last frame was in, start and end in ticks: a frame
    /// outside it is a new beat. Looked up once per beat, never per frame.
    beat: Option<(i64, i64)>,
}

/// Duration of a click in seconds. Short pop.
const CLICK_DURATION: f64 = 0.012;
/// Volume of the click.
///
/// Tracks the instruments' headroom trims, so the click sits where it always
/// did relative to the music. Those trims are around 0.18 on the output
/// stage; at the original 0.35 the click would peak near 0.59, several times
/// a chord, and playing along to it would be unpleasant at best.
///
/// This has to move whenever the trims do — it is not mixed through a track
/// and has no fader of its own, so nothing else can compensate for it. See
/// `OUTPUT_TRIM` in phosphor-dsp's dx7.rs.
const CLICK_VOLUME: f32 = 0.0634;

impl Metronome {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            click_phase: 0.0,
            is_downbeat: false,
            clicking: false,
            last_beat: -1,
            beat: None,
        }
    }

    /// Generate metronome audio for one buffer and mix it into the output.
    /// `output` is interleaved stereo [L, R, L, R, ...]. `ticks_per_sample`
    /// is the block's, as the mixer worked it out from the map.
    ///
    /// `lag` is how many frames late the mix is heard because of its
    /// plugins' delay compensation: the click is held back as much, so it
    /// stays on the beat of the music rather than ahead of it.
    pub fn process(&mut self, output: &mut [f32], transport: &Transport, map: &TempoMap, ticks_per_sample: f64, lag: usize) {
        if !transport.is_metronome_on() || !transport.is_playing() {
            return;
        }
        self.render(output, transport.position_ticks() - behind(lag, ticks_per_sample), ticks_per_sample, |tick| {
            map.beat_at(tick)
        });
    }

    /// The count-in's bars of click, on the countdown's own timeline.
    ///
    /// Always sounds, whatever the metronome switch says: a silent count-in
    /// is dead air, and the click *is* the count. `elapsed_tick` runs from
    /// zero at the top of the countdown, and the countdown's bars are bars
    /// of `sig`, the signature the take starts in, so beat one of each
    /// counted bar pops the downbeat voice exactly as the song's bars do.
    /// Held back by `lag` frames, as [`Metronome::process`] is, so the count
    /// leads into the music as it is heard.
    pub fn count_in(&mut self, output: &mut [f32], elapsed_tick: i64, sig: Signature, ticks_per_sample: f64, lag: usize) {
        let bar = sig.bar_ticks();
        self.render(output, elapsed_tick - behind(lag, ticks_per_sample), ticks_per_sample, |tick| {
            let start = tick.div_euclid(bar) * bar;
            beat_in_bar(sig, sig.clicks(), start, start + bar, tick)
        });
    }

    fn render(&mut self, output: &mut [f32], current_tick: i64, ticks_per_sample: f64, beat_at: impl Fn(i64) -> Beat) {
        let num_frames = output.len() / 2;

        for i in 0..num_frames {
            let frame_tick = current_tick + (i as f64 * ticks_per_sample) as i64;

            // A new beat when the frame has left the one it was in — and a
            // click on it, if the bar's grouping says this beat clicks.
            let inside = self.beat.is_some_and(|(start, end)| frame_tick >= start && frame_tick < end);
            if !inside && frame_tick >= 0 {
                let beat = beat_at(frame_tick);
                self.beat = Some((beat.start, beat.end));
                if let Some(accent) = beat.click {
                    self.clicking = true;
                    self.click_phase = 0.0;
                    self.is_downbeat = accent == crate::tempo_map::Accent::Downbeat;
                }
            }

            // Generate click sound
            if self.clicking {
                let t = self.click_phase / self.sample_rate;

                if t > CLICK_DURATION {
                    self.clicking = false;
                } else {
                    let sample = self.generate_click(t);
                    let idx = i * 2;
                    output[idx] += sample;
                    output[idx + 1] += sample;
                }

                self.click_phase += 1.0;
            }
        }
    }

    /// Generate one sample of the click sound.
    /// MPC 2000xl style: short band-passed noise burst with fast exponential decay.
    /// Downbeat is higher pitched and slightly louder.
    fn generate_click(&self, t: f64) -> f32 {
        let decay = (-t * 500.0).exp(); // fast exponential decay

        let (freq, volume) = if self.is_downbeat {
            (1800.0, CLICK_VOLUME * 1.3) // higher, louder pop for beat 1
        } else {
            (1200.0, CLICK_VOLUME) // lower pop for other beats
        };

        // Sine burst with noise — gives that percussive "pop" character
        let sine = (t * freq * std::f64::consts::TAU).sin();
        // Add a bit of filtered noise for texture
        let noise = ((t * 7919.0).sin() * (t * 3571.0).cos()) * 0.3;

        ((sine + noise) * decay * volume as f64) as f32
    }

    /// The practice click: a free-running metronome on its own sample
    /// clock, nothing to do with the transport. `beat_phase` is advanced by
    /// the caller between blocks. `pattern` 0 clicks every beat with a
    /// downbeat accent; 1 clicks beats 2 and 4 only — the jazz convention,
    /// where the click is the drummer's hi-hat and beats 1 and 3 are yours
    /// to feel.
    pub fn practice_click(
        &mut self,
        output: &mut [f32],
        bpm: f64,
        pattern: u8,
        beat_phase: &mut f64,
    ) {
        let num_frames = output.len() / 2;
        let beats_per_sample = bpm / (60.0 * self.sample_rate);
        for i in 0..num_frames {
            let beat_now = *beat_phase + i as f64 * beats_per_sample;
            let abs_beat = beat_now.floor() as i64;
            if abs_beat != self.last_beat && beat_now >= 0.0 {
                self.last_beat = abs_beat;
                let beat_in_bar = abs_beat.rem_euclid(4);
                let sounds = match pattern {
                    1 => beat_in_bar == 1 || beat_in_bar == 3,
                    _ => true,
                };
                if sounds {
                    self.clicking = true;
                    self.click_phase = 0.0;
                    self.is_downbeat = pattern == 0 && beat_in_bar == 0;
                }
            }
            if self.clicking {
                let t = self.click_phase / self.sample_rate;
                if t > CLICK_DURATION {
                    self.clicking = false;
                } else {
                    let sample = self.generate_click(t);
                    let idx = i * 2;
                    output[idx] += sample;
                    output[idx + 1] += sample;
                }
                self.click_phase += 1.0;
            }
        }
        *beat_phase += num_frames as f64 * beats_per_sample;
    }

    /// Reset state (e.g., on transport stop).
    pub fn reset(&mut self) {
        self.clicking = false;
        self.click_phase = 0.0;
        self.last_beat = -1;
        self.beat = None;
    }
}

/// `lag` frames of delay compensation, in ticks: how far behind the
/// transport the click is placed so it lands with the music as heard.
fn behind(lag: usize, ticks_per_sample: f64) -> i64 {
    (lag as f64 * ticks_per_sample).round() as i64
}

#[cfg(test)]
mod tests {
    /// The count-in is held back by the plugins' delay as the song's click
    /// is: its first click sounds `lag` frames later.
    #[test]
    fn the_count_in_waits_for_the_plugins_delay() {
        use crate::tempo_map::Signature;
        let first = |lag: usize| {
            let mut metronome = super::Metronome::new(48_000.0);
            let mut out = vec![0.0f32; 512 * 2];
            metronome.count_in(&mut out, 0, Signature::COMMON, 0.02, lag);
            out.chunks(2).position(|f| f[0] != 0.0).expect("the count clicks")
        };
        assert_eq!(first(100), first(0) + 100, "the count clicked ahead of the music");
    }

    use super::*;
    use crate::tempo_map::MeterPoint;
    use std::sync::Arc;

    /// One block of the song's click at the transport's tempo, in 4/4.
    fn click(met: &mut Metronome, output: &mut [f32], transport: &Transport) {
        let tps = transport.tempo_bpm() * Transport::PPQ as f64 / (60.0 * met.sample_rate);
        met.process(output, transport, &TempoMap::default(), tps, 0);
    }

    #[test]
    fn metronome_silent_when_off() {
        let transport = Arc::new(Transport::new(120.0));
        transport.play();
        // metronome is off by default
        let mut met = Metronome::new(44100.0);
        let mut output = vec![0.0f32; 512];
        click(&mut met, &mut output, &transport);
        assert!(output.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn metronome_produces_sound_when_on() {
        let transport = Arc::new(Transport::new(120.0));
        transport.play();
        transport.toggle_metronome();
        let mut met = Metronome::new(44100.0);
        let mut output = vec![0.0f32; 512];
        click(&mut met, &mut output, &transport);
        let peak = output.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!(peak > 0.01, "Metronome should produce sound, peak={peak}");
    }

    #[test]
    fn metronome_silent_when_not_playing() {
        let transport = Arc::new(Transport::new(120.0));
        transport.toggle_metronome();
        // NOT playing
        let mut met = Metronome::new(44100.0);
        let mut output = vec![0.0f32; 512];
        click(&mut met, &mut output, &transport);
        assert!(output.iter().all(|&s| s == 0.0));
    }

    #[test]
    fn metronome_output_is_finite() {
        let transport = Arc::new(Transport::new(120.0));
        transport.play();
        transport.toggle_metronome();
        let mut met = Metronome::new(44100.0);
        for _ in 0..1000 {
            let mut output = vec![0.0f32; 512];
            click(&mut met, &mut output, &transport);
            assert!(output.iter().all(|s| s.is_finite()), "Output must be finite");
            transport.advance(256, 44100);
        }
    }

    /// Render the click through a mixer playing `map` — the audio thread's
    /// own path, tempo per block and transport and all — and say where each
    /// click starts, in frames, and how loud it peaks.
    fn rendered_clicks(map: TempoMap, seconds: u32) -> Vec<(usize, f32)> {
        use crate::mixer::{clip_snapshot_channel, mixer_command_channel, Mixer, MixerCommand};
        const RATE: u32 = 48_000;
        let (tx, rx) = mixer_command_channel();
        let (clip_tx, _takes) = clip_snapshot_channel();
        let mut mixer = Mixer::offline(rx, Arc::new(crate::engine::VuLevels::new()), clip_tx, RATE, 256, 1);
        tx.send(MixerCommand::SetTempoMap(Arc::new(map))).unwrap();
        let transport = Transport::new(120.0);
        transport.play();
        transport.toggle_metronome();
        let mut out: Vec<f32> = Vec::new();
        let mut block = vec![0.0f32; 512];
        for _ in 0..(RATE * seconds / 256) {
            block.fill(0.0);
            mixer.process(&mut block, &[], &transport);
            out.extend(block.iter().step_by(2));
            transport.advance_on(256, RATE, mixer.tempo_map());
        }
        // A click is 12 ms of sound; anything after a gap longer than that
        // is the next one.
        let mut clicks: Vec<(usize, f32)> = Vec::new();
        let mut last = None;
        for (frame, s) in out.iter().enumerate() {
            if *s == 0.0 {
                continue;
            }
            match last {
                Some(at) if frame - at < 1000 => {
                    let peak = &mut clicks.last_mut().unwrap().1;
                    *peak = peak.max(s.abs());
                }
                _ => clicks.push((frame, s.abs())),
            }
            last = Some(frame);
        }
        clicks
    }

    /// 3/4 then 7/8 at 120 bpm: three quarter clicks, then the 7/8's groups
    /// — 2+2+3 eighths — with beat one of every bar the loud one. At 48 kHz
    /// a tick is 25 frames. A click may land up to two ticks late — the
    /// block's position and each frame's tick are both whole ticks, floored
    /// — and never early; its first sample is silent (the burst starts at
    /// zero), so the first one heard is a frame after that.
    #[test]
    fn clicks_land_on_the_beats_of_three_four_and_seven_eight() {
        let sig = |num, den| crate::tempo_map::Signature::new(num, den).unwrap();
        let map = TempoMap::new(
            vec![crate::tempo_map::TempoPoint { tick: 0, centibpm: 12_000, ramp: false }],
            vec![MeterPoint { tick: 0, sig: sig(3, 4) }, MeterPoint { tick: 2880, sig: sig(7, 8) }],
        );
        let clicks = rendered_clicks(map, 5);
        let want_ticks = [0, 960, 1920, 2880, 3840, 4800, 6240, 7200, 8160];
        let downbeats = [0usize, 3, 6];
        assert!(clicks.len() >= want_ticks.len(), "only {} clicks: {clicks:?}", clicks.len());
        for (i, tick) in want_ticks.iter().enumerate() {
            let (frame, _) = clicks[i];
            let want = (*tick * 25) as usize;
            assert!(frame >= want && frame <= want + 51, "click {i} at frame {frame}, wanted {want}");
        }
        let loud = |i: usize| clicks[i].1;
        for d in downbeats {
            for other in [1usize, 2, 4, 5, 7, 8] {
                assert!(loud(d) > loud(other) * 1.15, "click {d} is not the accent over click {other}: {clicks:?}");
            }
        }
    }

    /// The click follows a tempo change: 120 for a bar, then 240, where a
    /// tick is 12.5 frames.
    #[test]
    fn clicks_follow_a_tempo_change() {
        let map = TempoMap::new(
            vec![
                crate::tempo_map::TempoPoint { tick: 0, centibpm: 12_000, ramp: false },
                crate::tempo_map::TempoPoint { tick: 3840, centibpm: 24_000, ramp: false },
            ],
            Vec::new(),
        );
        let clicks = rendered_clicks(map, 3);
        // Bar 1: a beat every half second; bar 2: every quarter second.
        let frames: Vec<usize> = clicks.iter().map(|c| c.0).take(8).collect();
        let want = [0usize, 24_000, 48_000, 72_000, 96_000, 108_000, 120_000, 132_000];
        for (i, (got, want)) in frames.iter().zip(want).enumerate() {
            let late = if i < 4 { 51 } else { 26 };
            assert!(*got >= want && *got <= want + late, "{frames:?}");
        }
    }

    #[test]
    fn click_sounds_differ_by_beat_type() {
        // The generate_click function uses different freq/volume for downbeat vs regular
        // Test by calling the underlying math directly
        let t: f64 = 0.002;
        let decay = (-t * 500.0_f64).exp();
        let sine_down = (t * 1800.0 * std::f64::consts::TAU).sin();
        let sine_reg = (t * 1200.0 * std::f64::consts::TAU).sin();
        let down_sample = sine_down * decay * 0.35 * 1.3;
        let reg_sample = sine_reg * decay * 0.35;
        assert!((down_sample - reg_sample).abs() > 0.01,
            "Downbeat and regular click should differ: down={down_sample} reg={reg_sample}");
    }
}
