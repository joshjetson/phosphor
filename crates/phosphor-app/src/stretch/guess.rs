//! What tempo a loop was made at — guessed when it is loaded, shown beside
//! it, and corrected by the player when the guess is wrong.
//!
//! Three questions, asked in the order a producer would:
//!
//! 1. **The file's name.** Sample packs say it: `loop_120bpm`, `Drums 90
//!    BPM`, `bpm128`. A number right beside `bpm` is taken as said. A bare
//!    number (`break 92`) counts only when the length agrees with it, so
//!    `kick_808` and `take_2024` are not tempos.
//! 2. **Whole bars.** A loop is a whole number of bars long. For 1, 2, 4, 8
//!    and 16 bars (then 3, 6 and 12) the length gives a tempo; one that is
//!    a whole BPM between 70 and 180, to within a couple of milliseconds of
//!    length, is a fit. Of the fits, the nearest the song's tempo wins —
//!    the other halves and doubles are a key away on the panel.
//! 3. **The beat itself.** A loop with a pickup, or trimmed by hand a few
//!    milliseconds out, fits no whole bar. The hits are then listened to —
//!    the chop's onset curve, autocorrelated across the tempos a beat can
//!    be — and the strongest period wins, or its half or double when that
//!    is nearly as strong and nearer the song. When that tempo makes the length
//!    whole bars give or take 2 %, it is snapped onto them.
//!
//! A sound none of this fits is a one-shot: its sync starts off, which is
//! what a kick or a crash wants.

use std::ops::RangeInclusive;

use phosphor_plugin::sample::SamplePcm;

use crate::sampler::chop::onset::{OnsetCurve, DEFAULT_SENSITIVITY};
use crate::sampler::chop::Band;

/// The tempos a guess from the length or the beat may land on. Outside it,
/// a loop is far more likely half or double something inside it.
pub const GUESS_RANGE: RangeInclusive<f64> = 70.0..=180.0;

/// The tempos a name may state. Wider: a name saying `60bpm` is not a
/// guess, it is the maker's word.
const NAME_RANGE: RangeInclusive<f64> = 40.0..=300.0;

/// Bar counts a loop comes in: the powers of two, and only when none of
/// them fits, three, six and twelve. Asked together, four bars of 90 would
/// also be six bars of 135 — nearer a 120 song, and wrong.
const BARS: [&[u32]; 2] = [&[1, 2, 4, 8, 16], &[3, 6, 12]];

/// How close a length must be to whole bars at a whole BPM to be a fit, in
/// seconds. Sample-pack loops are cut to the frame; a couple of
/// milliseconds forgives a rounding and still turns away almost every
/// one-shot.
const FIT_SECONDS: f64 = 0.002;

/// How close a bare number in a name must be to a whole-bar tempo.
const NAME_AGREES: f64 = 0.01;

/// How close the beat's tempo must make the length to whole bars to snap.
const SNAP: f64 = 0.02;

/// How near the beat (or its half or double) a whole-bar tempo must be for
/// the two to agree, as a ratio: 3 %, a little over the beat's own
/// resolution at a 5 ms hop.
const AGREES: f64 = 0.03;

/// How far from the grid a hit may land and still be on it, in seconds.
const GRID_SLACK: f64 = 0.020;

/// Longer than this is not a loop, and the beat is not listened for: the
/// onset curve and its autocorrelation are the one part of a guess that
/// costs, and they run on the UI thread as a sound is loaded. At this
/// length the worst case measured 20 ms in a release build on an M-series
/// Mac (0.4 s in a debug one), growing with the length; a Raspberry Pi 4
/// is several times slower, which is why the bound is half a minute.
const BEAT_LONGEST: f64 = 30.0;

/// How nearly half or double the beat's tempo must score to be as good a
/// guess as the tempo itself. Generous: the comb always leans to the slower
/// of the two, whose teeth reach further into the bars, and half and double
/// time are the same groove — the song is the better judge.
const NEAR_TIE: f64 = 0.5;

/// Where a guess came from — what the load's flash says, so a player can
/// tell a maker's word from a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Name,
    Bars,
    Beat,
}

impl Source {
    /// "name", "length", "beat": what the load's flash puts in brackets.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Bars => "length",
            Self::Beat => "beat",
        }
    }
}

/// A loop's tempo, and whether the sound is a loop at all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guess {
    pub bpm: f64,
    /// A whole number of bars long at `bpm`: what makes `beats` its sync to
    /// start on. A tempo found for a sound that is not one stays known —
    /// it is the number shown if the player turns sync on — but the sound
    /// starts unsynced.
    pub is_loop: bool,
    pub source: Source,
    /// A hit for every beat or more, on the grid at `bpm`: a beat rather
    /// than a held sound — see [`auto_sync`].
    pub percussive: bool,
}

/// The guess for `region` of `pcm`, loaded from a file whose stem is
/// `name`, in a song at `song_bpm` with `quarters_per_bar` beats in its bar.
/// `None` when nothing about the sound says a tempo.
#[must_use]
pub fn guess(
    name: &str,
    pcm: &SamplePcm,
    (start, end): (u64, u64),
    quarters_per_bar: f64,
    song_bpm: f64,
) -> Option<Guess> {
    let seconds = end.saturating_sub(start) as f64 / f64::from(pcm.sample_rate.max(1.0));
    if seconds <= 0.0 {
        return None;
    }
    // The hits are listened to once: for the beat they repeat at, for
    // where they fall — what a length that fits whole bars is checked
    // against, and what finds the tempo when no length fits — and for
    // whether the sound is a beat at all.
    let curve = (seconds <= BEAT_LONGEST).then(|| OnsetCurve::analyse(pcm, start, end, Band::Full));
    let heard = curve.as_ref().and_then(|c| beat_of(c, pcm.sample_rate, song_bpm));
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let hits: Vec<f64> = curve.map_or_else(Vec::new, |c| {
        c.pick(pcm, DEFAULT_SENSITIVITY).iter().map(|m| m.frame.saturating_sub(start) as f64 / rate).collect()
    });
    let percussive = |bpm: f64| percussive(bpm, seconds, &hits, pcm, start, quarters_per_bar);
    let words = name_tempos(name);
    if let Some(bpm) = words.tagged {
        let is_loop = bars_near(bpm, seconds, quarters_per_bar, SNAP).is_some();
        return Some(Guess { bpm, is_loop, source: Source::Name, percussive: percussive(bpm) });
    }
    if let Some(bpm) = words.bare.into_iter().find(|&bpm| bars_near(bpm, seconds, quarters_per_bar, NAME_AGREES).is_some()) {
        return Some(Guess { bpm, is_loop: true, source: Source::Name, percussive: percussive(bpm) });
    }
    let fits = |bpm: f64| {
        heard.is_none_or(|beat| [beat, beat * 2.0, beat / 2.0].iter().any(|b| apart(bpm, *b) < AGREES))
            && on_grid(bpm, &hits)
    };
    if let Some(bpm) = whole_bars(seconds, quarters_per_bar, song_bpm, fits) {
        return Some(Guess { bpm, is_loop: true, source: Source::Bars, percussive: percussive(bpm) });
    }
    let beat = heard?;
    Some(match bars_near(beat, seconds, quarters_per_bar, SNAP) {
        Some(bars) => {
            let bpm = tempo_of(bars, seconds, quarters_per_bar);
            Guess { bpm, is_loop: true, source: Source::Beat, percussive: percussive(bpm) }
        }
        None => {
            let bpm = (beat * 10.0).round() / 10.0;
            Guess { bpm, is_loop: false, source: Source::Beat, percussive: percussive(bpm) }
        }
    })
}

/// Whether a sound of `seconds` with `hits` (seconds from frame `start` of
/// `pcm`) is a beat at `bpm`: its hits on the grid, at least one a bar, and
/// most of them struck — a sound out of near silence or over what was
/// sounding, that falls away again within a fifth of a second. Sharpness,
/// not how many: a kick on beat one alone is a beat, where a pad, a riser
/// or a held vocal swells in and holds, and a length that happens to be
/// whole bars does not make it a loop.
fn percussive(bpm: f64, seconds: f64, hits: &[f64], pcm: &SamplePcm, start: u64, quarters_per_bar: f64) -> bool {
    let bars = bars_at(bpm, seconds, quarters_per_bar);
    if hits.is_empty() || (hits.len() as f64) < bars.floor().max(1.0) || !on_grid(bpm, hits) {
        return false;
    }
    let struck = hits.iter().filter(|&&at| struck(pcm, start, at)).count();
    struck * 3 >= hits.len() * 2
}

/// Whether the sound at `at` seconds past frame `start` is struck: its
/// first moment four times as loud as the 25 ms before, and what it leaves
/// 80–180 ms on fallen to under seven tenths of that moment — a kick's
/// body measures about a half, a held note all of it. The windows stand a
/// few milliseconds off the hit, which the detector places to its 5 ms hop.
fn struck(pcm: &SamplePcm, start: u64, at: f64) -> bool {
    let rate = f64::from(pcm.sample_rate.max(1.0));
    let frame = |seconds: f64| (start as f64 + (at + seconds) * rate).max(0.0) as u64;
    let level = |from: f64, to: f64| {
        let (a, b) = (frame(from), frame(to).min(pcm.frames()));
        let channels = usize::from(pcm.channels.max(1));
        let (mut sum, mut n) = (0.0f64, 0u64);
        for f in a..b {
            let s = f64::from(pcm.data[f as usize * channels]);
            sum += s * s;
            n += 1;
        }
        if n == 0 { 0.0 } else { (sum / n as f64).sqrt() }
    };
    let (before, head, after) = (level(-0.030, -0.005), level(-0.002, 0.012), level(0.080, 0.180));
    head > 1.0e-4 && head >= before * 4.0 && after <= head * 0.7
}

/// How a sound brought onto the timeline starts following the tempo, from
/// its guess — sync only when it is plainly a loop. A name that says its
/// tempo is the maker's word: it follows, by `beats` when it is a beat and
/// `smooth` when it is held, tonal material. A length that is whole bars
/// is only a loop when the hits say so too, and then it is a beat. Anything
/// else plays as it is; its tempo stays known, so `w` syncs it from the
/// right one.
#[must_use]
pub fn auto_sync(guess: &Guess) -> super::SyncMode {
    use super::SyncMode;
    match (guess.is_loop, guess.source, guess.percussive) {
        (true, _, true) => SyncMode::Beats,
        (true, Source::Name, false) => SyncMode::Smooth,
        _ => SyncMode::Off,
    }
}

/// The tempo that makes `seconds` exactly `bars` bars.
fn tempo_of(bars: u32, seconds: f64, quarters_per_bar: f64) -> f64 {
    f64::from(bars) * quarters_per_bar * 60.0 / seconds
}

/// How many bars `seconds` lasts at `bpm`, unrounded, in a bar of
/// `quarters_per_bar` quarter notes — the one bar count every part of the
/// app that asks "how many bars is this loop" reads.
#[must_use]
pub fn bars_at(bpm: f64, seconds: f64, quarters_per_bar: f64) -> f64 {
    seconds * bpm / (60.0 * quarters_per_bar.max(f64::MIN_POSITIVE))
}

/// The whole number of bars `seconds` is at `bpm`, give or take `within`
/// of the length — `None` when it is not near any.
fn bars_near(bpm: f64, seconds: f64, quarters_per_bar: f64, within: f64) -> Option<u32> {
    let bars = bars_at(bpm, seconds, quarters_per_bar);
    let whole = bars.round();
    (whole >= 1.0 && (bars - whole).abs() <= whole * within).then_some(whole as u32)
}

/// The whole-bar tempo nearest `song_bpm` that `seconds` fits and the
/// sound itself does not argue with (`fits`), if any.
///
/// A round length is not proof of a loop: a second and a half is one bar of
/// 160, and so is a recording of four hits a quarter second apart, which is
/// 120 and three quarters of a bar. The hits are what tell the two apart.
fn whole_bars(seconds: f64, quarters_per_bar: f64, song_bpm: f64, fits: impl Fn(f64) -> bool) -> Option<f64> {
    BARS.iter().find_map(|counts| {
        counts
            .iter()
            .filter_map(|&bars| {
                let whole = tempo_of(bars, seconds, quarters_per_bar).round();
                let length = f64::from(bars) * quarters_per_bar * 60.0 / whole;
                (GUESS_RANGE.contains(&whole) && (length - seconds).abs() <= FIT_SECONDS && fits(whole)).then_some(whole)
            })
            // `min_by` keeps the first of equals: fewer bars wins a tie.
            .min_by(|&a, &b| apart(a, song_bpm).total_cmp(&apart(b, song_bpm)))
    })
}

/// How far apart two tempos are, as a ratio either way: 90 is as far from
/// 120 as 160 is.
fn apart(a: f64, b: f64) -> f64 {
    (a.max(1.0) / b.max(1.0)).ln().abs()
}

/// The tempos a file's name states.
#[derive(Debug, Default, PartialEq)]
struct NameTempos {
    /// A number right beside `bpm`.
    tagged: Option<f64>,
    /// Numbers on their own that could be a tempo.
    bare: Vec<f64>,
}

/// Read a name for tempos. The stem is cut into words of letters and
/// numbers (a number may carry one decimal point: `92.5bpm`), and a number
/// either side of the word `bpm` is the tagged one.
fn name_tempos(name: &str) -> NameTempos {
    #[derive(PartialEq)]
    enum Kind {
        Word,
        Number,
    }
    let mut tokens: Vec<(Kind, String)> = Vec::new();
    let chars: Vec<char> = name.to_lowercase().chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_digit() {
            let mut text = String::new();
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || (chars[i] == '.' && !text.contains('.') && chars.get(i + 1).is_some_and(char::is_ascii_digit)))
            {
                text.push(chars[i]);
                i += 1;
            }
            tokens.push((Kind::Number, text));
        } else if c.is_alphabetic() {
            let mut text = String::new();
            while i < chars.len() && chars[i].is_alphabetic() {
                text.push(chars[i]);
                i += 1;
            }
            tokens.push((Kind::Word, text));
        } else {
            i += 1;
        }
    }
    let mut out = NameTempos::default();
    for (k, (kind, text)) in tokens.iter().enumerate() {
        if *kind != Kind::Number {
            continue;
        }
        let Ok(value) = text.parse::<f64>() else { continue };
        let beside_bpm = [k.checked_sub(1), Some(k + 1)]
            .into_iter()
            .flatten()
            .any(|j| tokens.get(j).is_some_and(|(kind, word)| *kind == Kind::Word && word == "bpm"));
        if beside_bpm && NAME_RANGE.contains(&value) {
            out.tagged.get_or_insert(value);
        } else if GUESS_RANGE.contains(&value) {
            out.bare.push(value);
        }
    }
    out
}

/// Whether the hits (seconds from the start) sit where a loop at `bpm`
/// would put them: two in three within 20 ms of a sixteenth or a sixteenth
/// triplet. Two in three, so a swung loop's late sixteenths do not count
/// against it; nothing to check is no argument.
fn on_grid(bpm: f64, hits: &[f64]) -> bool {
    let near = |at: f64, unit: f64| {
        let off = at % unit;
        off.min(unit - off) <= GRID_SLACK
    };
    let on = hits.iter().filter(|&&at| near(at, 15.0 / bpm) || near(at, 10.0 / bpm)).count();
    on * 3 >= hits.len() * 2
}

/// The tempo the hits repeat at, if they clearly do.
///
/// The chop's onset curve — how far each 5 ms hop rises over the ones
/// before it — compared with itself one beat later, for every beat length
/// from 70 to 180 BPM a tenth of a BPM apart — and two and four beats
/// later, as much: a loop is a bar that repeats, and a period that is not a
/// whole beat of it (three sixteenths between two kicks, say) repeats once
/// and not over the bar. The comb's teeth have to carry a third of what the
/// curve carries against itself, or nothing repeats.
fn beat_of(curve: &OnsetCurve, sample_rate: f32, song_bpm: f64) -> Option<f64> {
    let (rise, hop) = curve.rises();
    let hop_seconds = hop as f64 / f64::from(sample_rate.max(1.0));
    let energy: f64 = rise.iter().map(|&r| f64::from(r) * f64::from(r)).sum::<f64>() / rise.len().max(1) as f64;
    if energy <= 0.0 {
        return None;
    }
    let lagged = |lag: f64| -> f64 {
        let whole = lag.floor() as usize;
        let t = lag - lag.floor();
        if whole + 1 >= rise.len() {
            return 0.0;
        }
        let n = rise.len() - whole - 1;
        let sum: f64 = (0..n)
            .map(|i| {
                let later = f64::from(rise[i + whole]) * (1.0 - t) + f64::from(rise[i + whole + 1]) * t;
                f64::from(rise[i]) * later
            })
            .sum();
        sum / n as f64
    };
    let lo = (GUESS_RANGE.start() * 10.0) as u32;
    let hi = (GUESS_RANGE.end() * 10.0) as u32;
    let scores: Vec<f64> = (lo..=hi)
        .map(|tenths| {
            let beat = 60.0 / (f64::from(tenths) / 10.0) / hop_seconds;
            lagged(beat) + lagged(2.0 * beat) + lagged(4.0 * beat)
        })
        .collect();
    let score_of = |bpm: f64| -> Option<f64> {
        let tenths = (bpm * 10.0).round() as u32;
        (lo..=hi).contains(&tenths).then(|| scores[(tenths - lo) as usize])
    };
    let (best, top) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, &score)| ((lo + i as u32) as f64 / 10.0, score))?;
    if top < energy {
        return None;
    }
    // Half and double time are the same beat to an autocorrelation, and the
    // comb's own preference between them is a coin toss on a busy loop.
    // When the other is nearly as strong, the song's tempo settles it.
    Some(
        [best / 2.0, best, best * 2.0]
            .into_iter()
            .filter(|&bpm| score_of(bpm).is_some_and(|score| score >= top * NEAR_TIE))
            .min_by(|&a, &b| apart(a, song_bpm).total_cmp(&apart(b, song_bpm)))
            .unwrap_or(best),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::chop::testkit::{loop_at, one_hit, Drum, SR};

    fn tempos(name: &str) -> NameTempos {
        name_tempos(name)
    }

    /// What comes onto the timeline synced: a drum loop, by `beats`; an
    /// eight-second pad — four bars at 120 to the frame — plays as it is,
    /// never sliced; the same pad named for its tempo follows, by `smooth`.
    #[test]
    fn only_a_plain_loop_syncs_on_its_own_and_a_pad_is_never_sliced() {
        use super::super::SyncMode;
        let drums = loop_at(120.0, 2, SR);
        let g = guess("break", &drums, (0, drums.frames()), 4.0, 120.0).unwrap();
        assert_eq!(auto_sync(&g), SyncMode::Beats, "{g:?}");
        let pad = crate::sampler::chop::testkit::sine(220.0, 8.0, SR);
        let g = guess("pad", &pad, (0, pad.frames()), 4.0, 120.0);
        assert!(g.is_none_or(|g| auto_sync(&g) == SyncMode::Off), "{g:?}");
        let g = guess("pad 120bpm", &pad, (0, pad.frames()), 4.0, 120.0).unwrap();
        assert_eq!(auto_sync(&g), SyncMode::Smooth, "{g:?}");
    }

    /// A kick on beat one of each bar and nothing else is still a beat:
    /// what makes a sound percussive is how its hits strike, not how many
    /// there are. It follows by `beats`, attacks kept, never `smooth`.
    #[test]
    fn a_sparse_kick_is_a_beat() {
        use super::super::SyncMode;
        let bar = (SR as f64 * 2.0) as usize;
        let mut data = vec![0.0f32; bar * 4];
        for b in 0..4 {
            let hit = one_hit(Drum::Kick, 0, bar, 0.9, SR);
            for (d, s) in data[b * bar..(b + 1) * bar].iter_mut().zip(hit) {
                *d += s;
            }
        }
        let kicks = SamplePcm { data, channels: 1, sample_rate: SR };
        let g = guess("kick 120bpm", &kicks, (0, kicks.frames()), 4.0, 120.0).unwrap();
        assert!(g.percussive, "{g:?}");
        assert_eq!(auto_sync(&g), SyncMode::Beats);
        // Untold its tempo, it is a beat all the same wherever it is taken
        // for a loop.
        if let Some(g) = guess("kick", &kicks, (0, kicks.frames()), 4.0, 120.0).filter(|g| g.is_loop) {
            assert_eq!(auto_sync(&g), SyncMode::Beats, "{g:?}");
        }
    }

    #[test]
    fn a_number_beside_bpm_is_the_tempo() {
        for (name, bpm) in [
            ("loop_120bpm", 120.0),
            ("Drums 90 BPM", 90.0),
            ("bpm128", 128.0),
            ("Drums_120BPM_Am", 120.0),
            ("vox 92.5bpm", 92.5),
            ("loop 100bpm", 100.0),
        ] {
            assert_eq!(tempos(name).tagged, Some(bpm), "{name}");
        }
    }

    #[test]
    fn numbers_that_are_not_tempos_are_not_taken() {
        assert_eq!(tempos("kick_808"), NameTempos::default());
        assert_eq!(tempos("take_2024"), NameTempos::default());
        assert_eq!(tempos("snare 3"), NameTempos::default());
        assert_eq!(tempos("break 92").bare, vec![92.0]);
        assert_eq!(tempos("break 92").tagged, None);
    }

    fn silence(seconds: f64) -> SamplePcm {
        SamplePcm { data: vec![0.0; (seconds * f64::from(SR)).round() as usize], channels: 1, sample_rate: SR }
    }

    fn guess_of(name: &str, pcm: &SamplePcm, song: f64) -> Option<Guess> {
        guess(name, pcm, (0, pcm.frames()), 4.0, song)
    }

    #[test]
    fn the_name_wins_and_says_whether_the_length_is_a_loop() {
        let four_bars = silence(9.6);
        let g = guess_of("loop 100bpm", &four_bars, 120.0).unwrap();
        assert_eq!((g.bpm, g.is_loop, g.source), (100.0, true, Source::Name));
        // A one-shot from a pack that tags everything keeps the tempo but
        // is not a loop.
        let hit = silence(0.4);
        let g = guess_of("snare 120bpm", &hit, 120.0).unwrap();
        assert!(!g.is_loop);
    }

    #[test]
    fn a_bare_number_counts_only_when_the_length_agrees() {
        let two_bars_92 = silence(2.0 * 4.0 * 60.0 / 92.0);
        assert_eq!(guess_of("break 92", &two_bars_92, 120.0).unwrap().bpm, 92.0);
        // 808 is no tempo; the length still is, and says 4 bars of 90.
        let four_bars_90 = silence(16.0 * 60.0 / 90.0);
        let g = guess_of("kick_808", &four_bars_90, 120.0).unwrap();
        assert_eq!((g.bpm, g.source), (90.0, Source::Bars));
    }

    /// Every whole-bar length at a whole tempo in range is found, and the
    /// fit nearest the song wins.
    #[test]
    fn whole_bars_at_every_tempo_in_range() {
        for bars in [1u32, 2, 4, 8] {
            for bpm in [70.0, 85.0, 100.0, 128.0, 140.0, 174.0, 180.0] {
                let seconds = f64::from(bars) * 4.0 * 60.0 / bpm;
                let fits = whole_bars(seconds, 4.0, bpm, |_| true);
                assert_eq!(fits, Some(bpm), "{bars} bars at {bpm}");
            }
        }
        // Two bars of 90 is also four of 180: the song decides.
        let seconds = 2.0 * 4.0 * 60.0 / 90.0;
        assert_eq!(whole_bars(seconds, 4.0, 100.0, |_| true), Some(90.0));
        assert_eq!(whole_bars(seconds, 4.0, 170.0, |_| true), Some(180.0));
        // In 6/8 a bar is three quarters.
        assert_eq!(whole_bars(2.0 * 3.0 * 60.0 / 120.0, 3.0, 120.0, |_| true), Some(120.0));
        // A fit the sound argues with is no fit.
        assert_eq!(whole_bars(1.5, 4.0, 120.0, |bpm| bpm != 160.0), None);
    }

    /// Four hits a quarter second apart in a second and a half: a round
    /// length, one bar of 160 — but the hits say 120, and three quarters of
    /// a bar is no loop.
    #[test]
    fn a_round_length_the_beat_disagrees_with_is_not_a_loop() {
        let mut data = vec![0.0f32; (1.5 * SR) as usize];
        for at in [0.1f32, 0.35, 0.6, 0.85] {
            let hit = one_hit(Drum::Snare, (at * SR) as usize, data.len(), 1.0, SR);
            data.iter_mut().zip(hit).for_each(|(d, h)| *d += h);
        }
        let pcm = SamplePcm { data, channels: 1, sample_rate: SR };
        assert!(guess_of("break", &pcm, 120.0).is_none_or(|g| !g.is_loop), "{:?}", guess_of("break", &pcm, 120.0));
    }

    #[test]
    fn hits_on_the_grid_are_on_it_and_a_swung_loop_still_is() {
        // 120 bpm: a sixteenth is 125 ms.
        assert!(on_grid(120.0, &[0.0, 0.25, 0.5, 0.625, 1.0]));
        assert!(!on_grid(120.0, &[0.06, 0.31, 0.56, 0.81]));
        // Every other sixteenth 30 ms late: swung, and still a loop.
        assert!(on_grid(120.0, &[0.0, 0.155, 0.25, 0.405, 0.5, 0.625]));
        assert!(on_grid(120.0, &[]));
    }

    #[test]
    fn a_one_shot_is_not_a_loop() {
        let kick = SamplePcm { data: one_hit(Drum::Kick, 0, (0.45 * SR) as usize, 1.0, SR), channels: 1, sample_rate: SR };
        assert_eq!(guess_of("kick", &kick, 120.0), None);
        // A crash a little under two seconds long fits no whole bar at a
        // whole tempo, and has no beat to find.
        let crash = SamplePcm { data: one_hit(Drum::Hat, 0, (1.913 * SR) as usize, 1.0, SR), channels: 1, sample_rate: SR };
        assert!(guess_of("crash", &crash, 120.0).is_none_or(|g| !g.is_loop));
    }

    /// A loop that fits no whole bar — a few milliseconds of sloppy trim —
    /// is found by its beat and snapped back onto its bars.
    #[test]
    fn the_beat_finds_a_sloppily_trimmed_loop() {
        let sloppy = |bpm: f64| {
            let full = loop_at(bpm, 4, SR);
            let trimmed = (full.frames() - (0.013 * f64::from(SR)) as u64) as usize;
            SamplePcm { data: full.data[..trimmed].to_vec(), ..full }
        };
        for bpm in [76.0, 90.0, 100.0, 128.0, 150.0, 174.0] {
            let g = guess_of("my break", &sloppy(bpm), bpm).unwrap();
            assert_eq!(g.source, Source::Beat);
            assert!(g.is_loop, "a 4-bar loop at {bpm} 13 ms short is not a loop: {g:?}");
            // Snapped onto four whole bars of what is left.
            assert!((g.bpm - bpm).abs() < bpm * 0.005, "{bpm}: {} bpm", g.bpm);
        }
        // Half and double time are one groove: the song picks.
        let loop_150 = sloppy(150.0);
        assert!((guess_of("b", &loop_150, 120.0).unwrap().bpm - 150.0).abs() < 1.0);
        assert!((guess_of("b", &loop_150, 70.0).unwrap().bpm - 75.0).abs() < 1.0);
    }

    /// A loop with a beat's pickup before its first bar: no whole bars, but
    /// the beat is still there, and the tempo is still known.
    #[test]
    fn the_beat_finds_the_tempo_of_a_loop_with_a_pickup() {
        let body = loop_at(96.0, 4, SR);
        let pickup = (60.0 / 96.0 * f64::from(SR) * 1.5) as usize;
        let mut data = vec![0.0f32; pickup];
        data.extend_from_slice(&body.data);
        let pcm = SamplePcm { data, ..body };
        let g = guess_of("break", &pcm, 100.0).unwrap();
        assert!((g.bpm - 96.0).abs() < 1.0, "{} bpm", g.bpm);
    }
}
