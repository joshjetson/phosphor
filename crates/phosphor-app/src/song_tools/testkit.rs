//! Songs for the song tools' tests, saved as a player saves them, into a
//! test's own scratch folder — never Phosphor's own.

use std::path::{Path, PathBuf};

use phosphor_core::clip::NoteSnapshot;
use phosphor_core::project::TrackKind;

use crate::export::headless::Opened;
use crate::state::{initial_tracks, Clip, FxInstance, FxType, InstrumentType, NavState, TrackState};

pub const BAR: i64 = 4 * phosphor_core::transport::Transport::PPQ;

/// A synth playing `notes` a bar at a time for `bars` bars, quiet enough
/// that a few of them leave the master's limiter alone.
pub fn synth(name: &str, notes: &[u8], bars: i64) -> TrackState {
    let mut track = TrackState::new(name, 0, false, TrackKind::Instrument, Vec::new());
    track.instrument_type = Some(InstrumentType::Synth);
    track.synth_params = crate::preset::defaults(InstrumentType::Synth);
    let bar = |at: i64| Clip::of_notes(at * BAR, BAR, notes.iter().map(|&n| NoteSnapshot::new(n, 70, 0, 1440)).collect());
    track.clips = (0..bars).map(bar).collect();
    track.volume = 0.7;
    track
}

/// A lead through a delay sending to the first return, and a bass: two
/// bars, with the returns and the master a new song has.
pub fn song() -> Vec<TrackState> {
    let mut lead = synth("lead", &[72, 76], 2);
    lead.fx_chain = vec![FxInstance::new(FxType::Delay, crate::fx::default_params(FxType::Delay))];
    lead.pan = -0.3;
    lead.sends[0] = 0.4;
    let bass = synth("bass", &[40], 2);
    let mut tracks = vec![lead, bass];
    tracks.extend(initial_tracks());
    tracks
}

/// `tracks` saved as `name`.phos in `dir`, at 120 bpm.
pub fn save(dir: &Path, name: &str, tracks: Vec<TrackState>) -> PathBuf {
    let path = dir.join(format!("{name}.phos"));
    let transport = phosphor_core::transport::Transport::new(120.0);
    crate::session::save(&path, &NavState::new(tracks), &transport).expect("the song saves");
    path
}

/// The song at `path`, read as the tools read it.
pub fn open(path: &Path) -> Opened {
    crate::export::headless::open(path, false, |_| {}).unwrap_or_else(|_| panic!("{} did not open", path.display()))
}

/// A stereo 1 kHz sine at `peak_db` for `seconds`, as a float WAV.
pub fn sine_wav(path: &Path, seconds: f32, peak_db: f32, channels: u16) {
    let spec = hound::WavSpec { channels, sample_rate: 48_000, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut out = hound::WavWriter::create(path, spec).unwrap();
    let amp = phosphor_dsp::meter::level_of(peak_db);
    for i in 0..(48_000.0 * seconds) as usize {
        let s = amp * (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin();
        for _ in 0..channels {
            out.write_sample(s).unwrap();
        }
    }
    out.finalize().unwrap();
}
