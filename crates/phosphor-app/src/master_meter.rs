//! The master's panel's reading of the mix: loudness as streaming services
//! measure it (momentary, short-term, integrated LUFS) and the true peak,
//! from what leaves for the speakers.
//!
//! The audio thread's share is the scope's: a copy of the master into a ring
//! (`MixerCommand::SetScopeTap`), and only while the panel is on the screen.
//! The measuring is here, on the screen's thread — the same meter the export
//! card reads its LUFS from, so the panel and the export agree.
//!
//! And the mono check, which is the master's other monitoring switch: it
//! changes what the speakers play, never what is measured or exported
//! (`MixerCommand::SetMonoCheck`).

use phosphor_core::record_tap::{record_tap, RecordTap, TakeReader, TapKeep};
use phosphor_dsp::meter::{LoudnessMeter, TruePeak};

/// A true peak above this is drawn red: the ceiling most streaming
/// services ask a master to stay under.
pub const TRUE_PEAK_CEILING_DB: f32 = -1.0;

/// The master's monitoring: the mono check, and the panel's reading while
/// the panel is up.
#[derive(Debug, Default)]
pub struct MasterWatch {
    /// The speakers play the mix summed to mono: a listening check only.
    pub mono: bool,
    /// The reading, while the master's panel is on the screen.
    pub meter: Option<Box<MasterMeter>>,
    /// Whether the song was playing at the last frame, so a play from stop
    /// starts the integrated reading over.
    pub was_playing: bool,
    /// The page's cursor, and whether Enter holds its level for h/l.
    pub row: PageRow,
    pub held: bool,
}

/// The master page's controls, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageRow {
    #[default]
    Level,
    Mute,
    Mono,
    Loudness,
}

impl PageRow {
    pub const ALL: [Self; 4] = [Self::Level, Self::Mute, Self::Mono, Self::Loudness];

    /// The row `delta` along, held at the ends.
    #[must_use]
    pub fn step(self, delta: i32) -> Self {
        let at = Self::ALL.iter().position(|&r| r == self).unwrap_or(0) as i32;
        Self::ALL[(at + delta).clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }
}

/// The loudness and true peak of the mix since the reading began.
pub struct MasterMeter {
    reader: TakeReader,
    chunk: Box<[f32]>,
    sample_rate: u32,
    loudness: LoudnessMeter,
    true_peak: TruePeak,
    /// The integrated reading, worked out again only when a new 400 ms
    /// block has come — ten times a second, not every frame.
    integrated: Option<f64>,
    integrated_at: usize,
}

impl std::fmt::Debug for MasterMeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MasterMeter").field("integrated", &self.integrated).finish_non_exhaustive()
    }
}

/// What the panel draws. Nothing measured yet is the default.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    pub momentary: Option<f64>,
    pub short_term: Option<f64>,
    pub integrated: Option<f64>,
    /// The loudest true peak since the reading began, in dBTP, or `None`
    /// while nothing has sounded.
    pub true_peak_db: Option<f32>,
}

impl MasterMeter {
    /// A reading of audio at `sample_rate`, with the mixer's end of its
    /// ring and what the screen must keep of it while the mixer holds it.
    #[must_use]
    pub fn open(sample_rate: u32) -> (Self, RecordTap, TapKeep) {
        let (tap, reader, keep) = record_tap(sample_rate);
        let meter = Self {
            reader,
            chunk: vec![0.0; 2048].into_boxed_slice(),
            sample_rate,
            loudness: LoudnessMeter::new(sample_rate),
            true_peak: TruePeak::new(),
            integrated: None,
            integrated_at: 0,
        };
        (meter, tap, keep)
    }

    /// Read what came since the last frame — bounded by the ring, a few
    /// seconds at most after a stall.
    pub fn update(&mut self) {
        while self.reader.pop_mark().is_some() {}
        loop {
            let got = self.reader.read(&mut self.chunk);
            if got == 0 {
                break;
            }
            let frames = &self.chunk[..got * 2];
            self.loudness.feed(frames);
            self.true_peak.feed(frames);
        }
        if self.loudness.blocks() != self.integrated_at {
            self.integrated_at = self.loudness.blocks();
            self.integrated = self.loudness.integrated();
        }
    }

    /// Start over: the integrated loudness and the held true peak from
    /// now — on a play from stop, or when the player asks.
    pub fn reset(&mut self) {
        self.loudness = LoudnessMeter::new(self.sample_rate);
        self.true_peak = TruePeak::new();
        self.integrated = None;
        self.integrated_at = 0;
    }

    #[must_use]
    pub fn reading(&self) -> Reading {
        let peak = self.true_peak.peak();
        Reading {
            momentary: self.loudness.momentary(),
            short_term: self.loudness.short_term(),
            integrated: self.integrated,
            true_peak_db: (peak > 0.0).then(|| 20.0 * peak.log10()),
        }
    }
}

/// A loudness as the panel writes it: `-14.2`, or `—` while nothing is
/// loud enough to measure.
#[must_use]
pub fn lufs_words(lufs: Option<f64>) -> String {
    lufs.map_or_else(|| "\u{2014}".to_string(), |l| format!("{l:.1}"))
}

/// Where the big streaming services play every song, in integrated LUFS:
/// a song louder than its target is turned down to it, so loudness past it
/// buys nothing there but the squashing it cost.
pub const STREAMING_TARGETS: [(&str, f64); 3] = [("Spotify", -14.0), ("Apple", -16.0), ("YouTube", -14.0)];

/// A master louder than this should keep its true peak under
/// [`LOUD_TRUE_PEAK_DB`]: Spotify's own advice, since its encoder overshoots
/// a loud master more.
pub const LOUD_LUFS: f64 = -14.0;
pub const LOUD_TRUE_PEAK_DB: f32 = -2.0;

/// What each streaming service turns a song of `integrated` LUFS down by,
/// in dB, never less than nothing.
#[must_use]
pub fn turn_downs(integrated: f64) -> [(&'static str, f64); 3] {
    STREAMING_TARGETS.map(|(service, target)| (service, (integrated - target).max(0.0)))
}

/// The turn-downs in the player's words, fitted to `width` columns: every
/// service where there is room, the first alone where there is not, and a
/// plain sentence when nothing is turned down. `None` before there is an
/// integrated loudness to judge by.
#[must_use]
pub fn turn_down_words(integrated: Option<f64>, width: usize) -> Option<String> {
    let downs = turn_downs(integrated?);
    if downs.iter().all(|&(_, db)| db < 0.05) {
        let long = "under every streaming target \u{00b7} nothing is turned down";
        return Some(if long.chars().count() <= width { long.to_string() } else { "not turned down".to_string() });
    }
    let all = downs.iter().map(|(service, db)| format!("{service} {db:.1}")).collect::<Vec<_>>().join(" \u{00b7} ");
    let long = format!("turned down by {all} dB");
    if long.chars().count() <= width {
        return Some(long);
    }
    let (service, db) = downs[0];
    Some(format!("{service} \u{2212}{db:.1}"))
}

/// Whether a master this loud peaks higher than streaming wants.
#[must_use]
pub fn too_hot(reading: &Reading) -> bool {
    reading.integrated.is_some_and(|i| i > LOUD_LUFS) && reading.true_peak_db.is_some_and(|tp| tp > LOUD_TRUE_PEAK_DB)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the tap carries reaches the reading: a tone pushed in reads its
    /// loudness and its peak, and a reset starts both over.
    #[test]
    fn the_tap_reaches_the_reading_and_a_reset_starts_over() {
        let (mut meter, mut tap, _keep) = MasterMeter::open(48_000);
        let amp = 10f32.powf(-20.0 / 20.0);
        for i in 0..48_000 {
            let s = amp * (std::f32::consts::TAU * 1_000.0 * i as f32 / 48_000.0).sin();
            tap.push(s, s);
            if i % 4_800 == 0 {
                meter.update();
            }
        }
        meter.update();
        let r = meter.reading();
        let m = r.momentary.unwrap();
        assert!((m + 20.0).abs() < 0.3, "a -20 dBFS tone read {m:.2} LUFS");
        assert!(r.integrated.is_some());
        assert!((r.true_peak_db.unwrap() + 20.0).abs() < 0.2);
        meter.reset();
        assert_eq!(meter.reading(), Reading { momentary: None, short_term: None, integrated: None, true_peak_db: None });
    }

    /// What each service turns a song down by, in words that fit, and a
    /// sentence when nothing is.
    #[test]
    fn the_turn_downs_read_in_plain_words() {
        let downs = turn_downs(-10.8);
        let expected = [("Spotify", 3.2), ("Apple", 5.2), ("YouTube", 3.2)];
        for ((service, db), (want_service, want_db)) in downs.iter().zip(expected) {
            assert_eq!(*service, want_service);
            assert!((db - want_db).abs() < 1e-9, "{service} {db}");
        }
        assert_eq!(turn_downs(-20.0).map(|(_, db)| db), [0.0; 3], "a quiet song is never turned up here");
        assert_eq!(turn_down_words(Some(-10.8), 80).as_deref(), Some("turned down by Spotify 3.2 \u{00b7} Apple 5.2 \u{00b7} YouTube 3.2 dB"));
        assert_eq!(turn_down_words(Some(-10.8), 20).as_deref(), Some("Spotify \u{2212}3.2"));
        assert_eq!(turn_down_words(Some(-18.0), 80).as_deref(), Some("under every streaming target \u{00b7} nothing is turned down"));
        assert_eq!(turn_down_words(None, 80), None);
        let hot = Reading { integrated: Some(-9.0), true_peak_db: Some(-1.0), ..Reading::default() };
        assert!(too_hot(&hot));
        assert!(!too_hot(&Reading { true_peak_db: Some(-2.5), ..hot }));
    }
}
