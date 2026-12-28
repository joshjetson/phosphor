//! Aim: the gain that lands the whole song on a loudness, found offline.
//!
//! The master's limiter is last in its chain, so what reaches it does not
//! depend on its gain. The song is rendered once with the chain cut just
//! before it, into a scratch file (a `.part` that is never committed, so
//! it goes when the job does, finished or not); then each pass plays that
//! file through a fresh limiter at a trial gain and the master fader, and
//! measures it as the export card does — integrated LUFS and the true peak.
//! A secant walk on the gain, held inside a bracket that bisects if the
//! walk strays, lands within ±0.05 LU in a few passes. What it finds is
//! exact for this song, not a guess from five seconds of it.
//!
//! The safety limiter is not run: a limiter at −1.0 dB or under, with the
//! fader at 0 dB or under, keeps it from ever acting (its own test proves
//! it), so it changes nothing the measure would see — and an aim asked for
//! with either set higher is refused, saying which.

use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use phosphor_dsp::fx::limiter::{Limiter, CEILING_DEFAULT_DB, GAIN_MAX_DB, PARAM_CEILING, PARAM_GAIN};
use phosphor_dsp::meter::{LoudnessMeter, TruePeak};

use crate::audio_file::part::{part_path, PartFile};
use crate::render::{render_unlimited, Progress, Song, Span, Stopped};
use crate::state::{FxType, TrackState};

/// The loudness aimed for: what Spotify, YouTube and Tidal play at.
pub const AIM_LUFS: f64 = -14.0;
/// Close enough, in LU: the export card shows a tenth.
const CLOSE_LU: f64 = 0.05;
/// The most passes after the first render.
pub const PASSES: usize = 8;
/// More limiting than this and the player is asked first.
pub const SQUASHED_DB: f32 = 12.0;
/// Frames a pass reads at a time.
const CHUNK: usize = 4096;

/// What an aim found.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aimed {
    pub gain_db: f32,
    pub lufs: f64,
    pub true_peak_db: f32,
    /// The most the limiter took off anywhere, in dB (positive).
    pub most_reduction_db: f32,
    /// Whether the loudness was reached: no gain in the knob's travel may
    /// get there (too quiet at its most, already too loud at none).
    pub reached: bool,
}

impl Aimed {
    /// The result card's line: "gain +4.3 dB → −14.0 LUFS · −1.0 dBTP · up
    /// to 5.1 dB of limiting".
    #[must_use]
    pub fn sentence(&self) -> String {
        format!(
            "gain {:+.1} dB \u{2192} {:.1} LUFS \u{00b7} {:.1} dBTP \u{00b7} up to {:.1} dB of limiting",
            self.gain_db, self.lufs, self.true_peak_db, self.most_reduction_db
        )
    }
}

/// The master's track and its limiter's slot, when the limiter is the last
/// effect in the master's chain that is in the signal — or why not, in the
/// player's words.
pub fn master_limiter(tracks: &[TrackState]) -> Result<(usize, usize), &'static str> {
    let master = tracks.iter().position(TrackState::is_master).ok_or("there is no master")?;
    let chain = &tracks[master].fx_chain;
    let last = chain.iter().rposition(|slot| !slot.bypass).ok_or("aim works on the master's limiter")?;
    if chain[last].fx_type != FxType::Limiter {
        return Err(if chain.iter().any(|s| s.fx_type == FxType::Limiter) {
            "aim works when the limiter is last on the master \u{00b7} move it to the end"
        } else {
            "aim works on the master's limiter"
        });
    }
    // The aim measures the limiter and the fader, not the safety limiter
    // behind them, which is exact only while that one has nothing to do:
    // a ceiling at or under −1 dB and a fader at or under 0 dB.
    if chain[last].params.get(PARAM_CEILING).is_some_and(|&c| c > CEILING_DEFAULT_DB) {
        return Err("aim needs the ceiling at \u{2212}1.0 dB or lower");
    }
    if tracks[master].volume > 1.0 {
        return Err("aim needs the master fader at 0 dB or lower");
    }
    Ok((master, last))
}

/// An aim, ready to run on its own thread.
pub struct Aim {
    /// The song with the master's chain cut before the limiter and its
    /// fader at unity: what the limiter hears.
    before: Song,
    span: Span,
    rate: u32,
    params: Vec<f32>,
    fader: f32,
    scratch: PathBuf,
}

impl Aim {
    /// An aim of `song` at `rate`, or why it cannot run.
    pub fn new(song: Song, rate: u32) -> Result<Self, String> {
        let (master, slot) = master_limiter(&song.tracks).map_err(str::to_string)?;
        let end = crate::timeline::arranged_end(&song.tracks, &song.tempo).ok_or("the song is empty")?;
        let mut before = song;
        let track = &mut before.tracks[master];
        let params = track.fx_chain[slot].params.clone();
        let fader = track.volume;
        track.fx_chain.truncate(slot);
        track.volume = 1.0;
        // One name per aim, so two at once (two windows, two tests) cannot
        // share a scratch file.
        static AIMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = AIMS.fetch_add(1, Ordering::Relaxed);
        sweep_stale();
        let scratch = std::env::temp_dir().join(format!("phosphor-aim-{}-{n}.f32", std::process::id()));
        Ok(Self { before, span: Span { start: 0, end, tail: true }, rate, params, fader, scratch })
    }

    /// Render once, then walk the gain to [`AIM_LUFS`]. `progress.frames`
    /// counts every frame rendered or read, `progress.cancel` stops it.
    pub fn run(&self, progress: &Progress) -> Result<Aimed, Stopped> {
        // Held for the whole walk, and dropped uncommitted whatever happens,
        // which takes the scratch file with it.
        let _scratch = self.render(progress)?;
        solve(self.params[PARAM_GAIN], |gain_db| self.measure(gain_db, progress))
    }

    /// Where the scratch file is made, for the tests that check it goes.
    #[cfg(test)]
    pub(crate) fn scratch_path(&self) -> &std::path::Path {
        &self.scratch
    }

    /// Frames the first render and every pass go through, for a progress
    /// bar: the song and a tail, at most.
    #[must_use]
    pub fn frames_per_pass(&self) -> u64 {
        crate::render::span_frames(self.span, self.rate, &self.before.tempo)
    }

    /// The limiter's input, into the scratch file.
    fn render(&self, progress: &Progress) -> Result<PartFile, Stopped> {
        let (part, file) = PartFile::create(&self.scratch).map_err(Stopped::Sink)?;
        let mut out = io::BufWriter::new(file);
        render_unlimited(&self.before, self.span, self.rate, phosphor_core::parallel::audio_threads(), progress, |block| {
            for sample in block {
                out.write_all(&sample.to_le_bytes())?;
            }
            Ok(())
        })?;
        out.flush().map_err(Stopped::Sink)?;
        Ok(part)
    }

    /// The song's loudness, true peak and deepest reduction through the
    /// limiter at `gain_db`.
    fn measure(&self, gain_db: f32, progress: &Progress) -> Result<Measured, Stopped> {
        let mut limiter = Limiter::new(f64::from(self.rate));
        for (index, &value) in self.params.iter().enumerate() {
            limiter.set_param_natural(index, value);
        }
        limiter.set_param_natural(PARAM_GAIN, gain_db);
        limiter.snap();
        limiter.reset();
        let mut reader = io::BufReader::new(std::fs::File::open(part_path(&self.scratch)).map_err(Stopped::Sink)?);
        let mut loudness = LoudnessMeter::new(self.rate);
        let mut peak = TruePeak::new();
        let mut most = 1.0f32;
        let (mut left, mut right, mut bytes) = (vec![0.0f32; CHUNK], vec![0.0f32; CHUNK], vec![0u8; CHUNK * 8]);
        let mut interleaved = vec![0.0f32; CHUNK * 2];
        let mut flush = limiter.latency();
        loop {
            if progress.cancel.load(Ordering::Relaxed) {
                return Err(Stopped::Cancelled);
            }
            let got = read_frames(&mut reader, &mut bytes).map_err(Stopped::Sink)?;
            // Past the end, the limiter's own delay of silence lets the last
            // of the song out.
            let frames = if got > 0 { got } else { flush.min(CHUNK) };
            if frames == 0 {
                break;
            }
            for i in 0..frames {
                let at = |k: usize| f32::from_le_bytes(bytes[k..k + 4].try_into().unwrap_or([0; 4]));
                (left[i], right[i]) = if got > 0 { (at(i * 8), at(i * 8 + 4)) } else { (0.0, 0.0) };
            }
            if got == 0 {
                flush -= frames;
            }
            limiter.process(&mut left[..frames], &mut right[..frames]);
            most = most.min(limiter.block_min_gain());
            for i in 0..frames {
                interleaved[2 * i] = left[i] * self.fader;
                interleaved[2 * i + 1] = right[i] * self.fader;
            }
            loudness.feed(&interleaved[..frames * 2]);
            peak.feed(&interleaved[..frames * 2]);
            progress.frames.fetch_add(frames as u64, Ordering::Relaxed);
        }
        Ok(Measured {
            lufs: loudness.integrated().unwrap_or(f64::NEG_INFINITY),
            true_peak_db: 20.0 * peak.peak().max(1e-9).log10(),
            // Plus nought, so no reduction reads 0.0 rather than −0.0.
            most_reduction_db: -20.0 * most.max(1e-9).log10() + 0.0,
        })
    }
}

/// Scratch files an aim left when Phosphor was killed mid-way (a finished
/// or cancelled one takes its own): any more than a day old go. A day, so
/// another Phosphor's aim running now is never touched.
fn sweep_stale() {
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    for entry in dir.flatten() {
        let name = entry.file_name();
        let stale = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > day);
        if name.to_string_lossy().starts_with("phosphor-aim-") && stale {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Whole frames read into `bytes`: as many as are left, up to its size.
fn read_frames(reader: &mut impl Read, bytes: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < bytes.len() {
        match reader.read(&mut bytes[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled / 8)
}

/// One pass's reading.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Measured {
    lufs: f64,
    true_peak_db: f32,
    most_reduction_db: f32,
}

/// The walk: from the gain the knob has, a step of the loudness still
/// wanted (a decibel of gain is about a decibel of loudness, less once the
/// limiter works), then secants, held inside the bracket the passes have
/// found and bisecting it whenever a secant would leave it.
fn solve(start: f32, mut measure: impl FnMut(f32) -> Result<Measured, Stopped>) -> Result<Aimed, Stopped> {
    let aimed = |gain_db: f32, m: Measured, reached: bool| Aimed { gain_db, lufs: m.lufs, true_peak_db: m.true_peak_db, most_reduction_db: m.most_reduction_db, reached };
    // Each a gain and the loudness it gave: the loudest trial still under
    // the aim, the quietest over it, and the one before this.
    type Trial = Option<(f32, f64)>;
    let (mut lo, mut hi, mut prev): (Trial, Trial, Trial) = (None, None, None);
    let mut gain = start.clamp(0.0, GAIN_MAX_DB);
    for _ in 0..=PASSES {
        let m = measure(gain)?;
        let miss = m.lufs - AIM_LUFS;
        if miss.abs() <= CLOSE_LU {
            return Ok(aimed(gain, m, true));
        }
        if miss < 0.0 {
            lo = Some((gain, m.lufs));
            if gain >= GAIN_MAX_DB {
                return Ok(aimed(gain, m, false));
            }
        } else {
            hi = Some((gain, m.lufs));
            if gain <= 0.0 {
                return Ok(aimed(gain, m, false));
            }
        }
        let guess = match prev {
            Some((g0, l0)) if (m.lufs - l0).abs() > 1e-6 => gain - (miss * f64::from(gain - g0) / (m.lufs - l0)) as f32,
            _ => gain - miss as f32,
        };
        let (floor, ceiling) = (lo.map_or(0.0, |b| b.0), hi.map_or(GAIN_MAX_DB, |b| b.0));
        prev = Some((gain, m.lufs));
        gain = if guess > floor && guess < ceiling {
            guess
        } else if guess >= ceiling && hi.is_none() {
            // Past the knob's travel with no loud side found yet: try its
            // end, which either brackets the aim or says it is out of reach.
            GAIN_MAX_DB
        } else if guess <= floor && lo.is_none() {
            0.0
        } else {
            (floor + ceiling) / 2.0
        };
    }
    let best = [lo, hi].into_iter().flatten().min_by(|a, b| (a.1 - AIM_LUFS).abs().total_cmp(&(b.1 - AIM_LUFS).abs()));
    let gain = best.map_or(gain, |b| b.0);
    Ok(aimed(gain, measure(gain)?, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A limiter-shaped loudness curve: a decibel of gain is a decibel of
    /// loudness until it limits, then less.
    fn curve(gain: f32) -> Measured {
        let g = f64::from(gain);
        let lufs = -24.0 + g - (g - 6.0).max(0.0).powi(2) / 30.0;
        Measured { lufs, true_peak_db: -1.0, most_reduction_db: (gain - 6.0).max(0.0) }
    }

    /// The walk lands within a twentieth of a LU in a handful of passes,
    /// from wherever the knob was.
    #[test]
    fn the_walk_lands_on_the_loudness() {
        for start in [0.0, 3.0, 12.0, 24.0] {
            let mut passes = 0;
            let aimed = solve(start, |g| {
                passes += 1;
                Ok(curve(g))
            })
            .expect("no stop");
            assert!(aimed.reached && (aimed.lufs - AIM_LUFS).abs() <= CLOSE_LU, "from {start}: {aimed:?}");
            assert!(passes <= 6, "from {start}: {passes} passes");
        }
    }

    /// Out of reach either way it says so rather than pretending.
    #[test]
    fn out_of_reach_is_said() {
        let quiet = solve(0.0, |g| Ok(Measured { lufs: -40.0 + f64::from(g) * 0.5, ..curve(g) })).expect("no stop");
        assert!(!quiet.reached && quiet.gain_db == GAIN_MAX_DB);
        let loud = solve(6.0, |g| Ok(Measured { lufs: -8.0 + f64::from(g) * 0.1, ..curve(g) })).expect("no stop");
        assert!(!loud.reached && loud.gain_db == 0.0);
    }

    /// Only a master whose last live effect is a limiter can be aimed.
    #[test]
    fn only_a_master_ending_in_a_limiter_is_aimed() {
        use crate::state::{initial_tracks, FxInstance};
        let mut tracks = initial_tracks();
        assert!(master_limiter(&tracks).is_err());
        let master = tracks.iter().position(TrackState::is_master).expect("a master");
        let lim = FxInstance::new(FxType::Limiter, crate::fx::default_params(FxType::Limiter));
        let eq = FxInstance::new(FxType::Eq, crate::fx::default_params(FxType::Eq));
        tracks[master].fx_chain = vec![lim.clone(), eq.clone()];
        assert_eq!(master_limiter(&tracks), Err("aim works when the limiter is last on the master \u{00b7} move it to the end"));
        tracks[master].fx_chain[1].bypass = true;
        assert_eq!(master_limiter(&tracks), Ok((master, 0)), "a bypassed effect after it is not in the way");
        tracks[master].fx_chain = vec![eq, lim];
        assert_eq!(master_limiter(&tracks), Ok((master, 1)));
        tracks[master].fx_chain[1].params[PARAM_CEILING] = -0.3;
        assert_eq!(master_limiter(&tracks), Err("aim needs the ceiling at \u{2212}1.0 dB or lower"));
        tracks[master].fx_chain[1].params[PARAM_CEILING] = -1.0;
        tracks[master].volume = 1.4;
        assert_eq!(master_limiter(&tracks), Err("aim needs the master fader at 0 dB or lower"));
    }
}
