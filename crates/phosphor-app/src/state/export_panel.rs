//! The export panel (Space+B): its rows, what they say, and the run.
//! Audio or MIDI: the format row picks, and a MIDI file has no rate to
//! choose.
//!
//! The quantize panel's grammar: j/k walk the rows, h/l change the one the
//! cursor is on, Enter acts, Esc backs out. It opens on "▶ export", so a
//! song exported once before goes out again as Space B Enter. While the
//! render runs the rows give way to its progress; when it is done, to what
//! it made.

use std::path::PathBuf;

use crate::export::{khz, mp3, stems, with_audio_extension, ExportSettings, Files, Format, Report, Running, What, RATES};

use phosphor_core::chord_map::ChordMap;
use phosphor_core::tempo_map::TempoMap;

use super::TrackState;

/// One row of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    What,
    /// The mix alone, or stems beside it; not there for a MIDI file.
    Files,
    Format,
    /// The MP3's bitrate; only there while the format writes an MP3.
    Bitrate,
    /// Not there for a MIDI file, which has no sound to sample.
    Rate,
    To,
    Export,
}

/// The rows, without and with the bitrate, and for a MIDI file.
const ROWS: [Row; 6] = [Row::What, Row::Files, Row::Format, Row::Rate, Row::To, Row::Export];
const ROWS_MP3: [Row; 7] = [Row::What, Row::Files, Row::Format, Row::Bitrate, Row::Rate, Row::To, Row::Export];
const ROWS_MIDI: [Row; 4] = [Row::What, Row::Format, Row::To, Row::Export];

/// What the panel is showing.
#[derive(Debug, Default)]
pub enum Phase {
    /// The rows.
    #[default]
    Settings,
    /// A render on its way.
    Running(Running),
    /// What the last one made.
    Done(Report),
}

/// What the rows need to know about the song to say themselves.
pub struct ExportView {
    /// The loop editor's own label for the brace (`3-6`), `None` when the
    /// brace has no length.
    pub brace: Option<String>,
    /// How many stems the song would make beside the mix
    /// ([`stems::plan`]).
    pub stems: usize,
}

/// The panel itself.
#[derive(Debug, Default)]
pub struct ExportPanel {
    pub open: bool,
    /// Index into [`ExportPanel::rows`].
    pub cursor: usize,
    /// The song's settings — saved in the session.
    pub settings: ExportSettings,
    /// The engine's rate: what "the song's" rate is. Set when the panel
    /// opens.
    pub song_rate: u32,
    /// Where the export goes and what it is called unless the song chose a
    /// name: set by the front end each time the panel opens — the export
    /// folder, and the session's name.
    pub folder: PathBuf,
    pub default_stem: String,
    pub phase: Phase,
    /// How many stems the running export writes beside the mix; `None`
    /// for the mix alone.
    pub stem_count: Option<usize>,
}

impl ExportPanel {
    /// The file the export will write — the WAV's name when it writes both.
    #[must_use]
    pub fn target(&self) -> PathBuf {
        let stem = self.settings.name.as_deref().unwrap_or(&self.default_stem);
        with_audio_extension(&self.folder.join(stem), self.settings.format.extension())
    }

    /// The folder a stems export would make now: named after the file,
    /// the next free name when that one is taken.
    #[must_use]
    pub fn stems_folder(&self) -> PathBuf {
        let target = self.target();
        let name = target.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        stems::folder_for(&self.folder, &name)
    }

    /// Open on the export row, settings as the song left them, at the
    /// song's rate.
    pub fn open(&mut self, song_rate: u32) {
        self.open = true;
        self.phase = Phase::Settings;
        self.song_rate = song_rate;
        self.cursor = self.rows().len() - 1;
    }

    /// What Enter does on the row under the cursor, in the words the hint
    /// bar and the panel's own footer both use.
    #[must_use]
    pub fn enter_word(&self) -> &'static str {
        match self.row() {
            Row::Export => "export",
            Row::To => "choose folder",
            _ => "change",
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.phase = Phase::Settings;
    }

    /// The rows, in order: the bitrate only while there is an MP3 to have
    /// one, the rate only while there is sound.
    #[must_use]
    pub fn rows(&self) -> &'static [Row] {
        match self.settings.format {
            Format::Midi => &ROWS_MIDI,
            format if format.mp3() => &ROWS_MP3,
            _ => &ROWS,
        }
    }

    /// The row under the cursor.
    #[must_use]
    pub fn row(&self) -> Row {
        let rows = self.rows();
        rows[self.cursor.min(rows.len() - 1)]
    }

    pub fn move_cursor(&mut self, delta: i32) {
        let last = self.rows().len() as i32 - 1;
        self.cursor = (self.cursor as i32 + delta).clamp(0, last) as usize;
    }

    /// The rates the rate row offers: the song's own first, then whichever
    /// of 44.1 and 48 it is not.
    fn rates(&self) -> Vec<u32> {
        std::iter::once(0).chain(RATES.into_iter().filter(|&r| r != self.song_rate)).collect()
    }

    /// h/l on the row under the cursor, stopping at the ends.
    pub fn adjust(&mut self, delta: i32) {
        self.change(delta, false);
    }

    /// Enter on a setting: the next choice, round to the first after the
    /// last — the way Enter steps a switch everywhere else.
    pub fn cycle(&mut self) {
        self.change(1, true);
    }

    fn change(&mut self, delta: i32, wrap: bool) {
        let row = self.row();
        let rates = self.rates();
        let s = &mut self.settings;
        match row {
            Row::What => s.what = step(&[What::Song, What::Brace], s.what, delta, wrap),
            Row::Files => s.files = step(&[Files::OneMix, Files::Stems], s.files, delta, wrap),
            Row::Format => s.format = step(&Format::ALL, s.format, delta, wrap),
            Row::Bitrate => s.mp3_kbps = step(&mp3::BITRATES, s.mp3_kbps, delta, wrap),
            Row::Rate => s.rate = step(&rates, s.rate, delta, wrap),
            Row::To | Row::Export => {}
        }
        // The bitrate and rate rows come and go with the format; the cursor
        // stays on the row it was on.
        if let Some(at) = self.rows().iter().position(|r| *r == row) {
            self.cursor = at;
        }
    }

    /// Every row as `(row, label, value)`.
    #[must_use]
    pub fn lines(&self, view: &ExportView) -> Vec<(Row, &'static str, String)> {
        let s = &self.settings;
        self.rows()
            .iter()
            .map(|&row| {
                let (label, value) = match row {
                    Row::What => ("what", match s.what {
                        What::Song => "song".to_string(),
                        What::Brace => match &view.brace {
                            Some(range) => format!("loop brace \u{00b7} {range}"),
                            None => "loop brace \u{00b7} not set (spc+l)".to_string(),
                        },
                    }),
                    Row::Files => ("files", match s.files {
                        Files::OneMix => "one mix".to_string(),
                        Files::Stems => format!("stems \u{00b7} {} + Master.wav", view.stems),
                    }),
                    Row::Format => ("format", format_label(s.format).to_string()),
                    Row::Bitrate => ("mp3", format!("{} kbps", s.mp3_kbps)),
                    Row::Rate => ("rate", match s.rate {
                        0 => format!("the song's \u{00b7} {}", khz(self.song_rate)),
                        rate => khz(rate),
                    }),
                    Row::To => ("to", self.to_text()),
                    // The cursor's own marker makes it "▶ export".
                    Row::Export => ("", "export".to_string()),
                };
                (row, label, value)
            })
            .collect()
    }

    /// Where the files go, as the `to` row reads it: the pair is the WAV's
    /// path and `+ .mp3`.
    fn to_text(&self) -> String {
        if self.settings.stems() {
            return format!("{}{}", self.stems_folder().display(), std::path::MAIN_SEPARATOR);
        }
        let path = self.target().display().to_string();
        if self.settings.format == Format::WavAndMp3 { format!("{path} + .mp3") } else { path }
    }
}

/// The next (or previous) value in `values` after `now`: stopping at the
/// ends, or going round when `wrap`.
fn step<T: Copy + PartialEq>(values: &[T], now: T, delta: i32, wrap: bool) -> T {
    let len = values.len() as i32;
    let at = values.iter().position(|v| *v == now).unwrap_or(0) as i32 + delta.signum();
    let at = if wrap { at.rem_euclid(len) } else { at.clamp(0, len - 1) };
    values[at as usize]
}

#[must_use]
pub fn format_label(format: Format) -> &'static str {
    match format {
        Format::Wav24 => "wav 24-bit",
        Format::Wav16 => "wav 16-bit \u{00b7} dithered",
        Format::WavFloat => "wav 32-bit float",
        Format::Mp3 => "mp3",
        Format::WavAndMp3 => "wav + mp3",
        Format::Midi => "midi \u{00b7} type 1",
    }
}

/// The line the panel shows when the mix is not the whole song. The file
/// plays it as it is now, and a player who forgot a solo should find out
/// before the export, not after.
///
/// Mute counts on every strip — the tracks, the two sends and the master,
/// each of which a mute takes out of the file — and solo on the tracks,
/// the only strips it means anything on. Worked out each time the panel is
/// drawn: a controller's buttons and faders reach the mix without going
/// through the keys, so a line made when the panel opened could go stale
/// under it.
#[must_use]
pub fn mix_warning(tracks: &[TrackState]) -> Option<String> {
    let instruments = || tracks.iter().filter(|t| !t.is_bus());
    let plural = |n: usize, one: &'static str, many: &'static str| if n == 1 { one } else { many };
    let mut parts = Vec::new();
    let muted = instruments().filter(|t| t.muted).count();
    if muted > 0 {
        parts.push(format!("{muted} {} muted", plural(muted, "track", "tracks")));
    }
    // A return by the letter its row wears: its place among the returns.
    let mut place = 0;
    for strip in tracks.iter().filter(|t| t.is_bus()) {
        if strip.muted {
            parts.push(format!("{} muted", strip_name(strip, place)));
        }
        place += usize::from(strip.return_slot().is_some());
    }
    let soloed = instruments().filter(|t| t.soloed).count();
    if soloed > 0 {
        let noun = if muted == 0 { plural(soloed, " track", " tracks") } else { "" };
        parts.push(format!("{soloed}{noun} soloed"));
    }
    (!parts.is_empty()).then(|| format!("{} \u{00b7} the file sounds as you hear it now", parts.join(", ")))
}

/// What a bus strip is called in a sentence.
fn strip_name(strip: &TrackState, place: usize) -> String {
    match strip.kind {
        phosphor_core::project::TrackKind::Return(_) => format!("send {}", super::returns::place_letter(place)),
        _ => "the master".into(),
    }
}

/// Sounds the song names that did not load, and so export silent: a
/// sampler's layers, and the audio clips whose take is missing. Both are
/// drawn red.
#[must_use]
pub fn missing_sounds(tracks: &[TrackState]) -> usize {
    let layers: usize =
        tracks.iter().filter_map(TrackState::engine_sampler).map(crate::sampler::SamplerState::missing_layers).sum();
    let recordings = tracks
        .iter()
        .flat_map(|t| t.clips.iter())
        .filter(|c| c.audio.as_ref().is_some_and(crate::state::AudioClip::is_missing))
        .count();
    layers + recordings
}

/// External synths heard in the song: they play on the far end of a cable,
/// so an audio file cannot have them. A MIDI file has their notes.
#[must_use]
pub fn external_synths(tracks: &[TrackState]) -> usize {
    tracks.iter().filter(|t| t.plays_hardware() && !t.muted).count()
}

/// What an audio file will be missing, said as exactly as it is: whole
/// external-synth tracks, or only the hardware layer of a Dream patch
/// whose other layers are in the file. `None` when nothing is.
#[must_use]
pub fn hardware_missing(tracks: &[TrackState]) -> Option<&'static str> {
    let heard = |t: &&TrackState| !t.muted && t.plays_hardware();
    let external = tracks.iter().filter(heard).filter(|t| t.external_out().is_some()).count();
    let dream = tracks.iter().filter(heard).filter(|t| t.dream_track().is_some()).count();
    Some(match (external, dream) {
        (0, 0) => return None,
        (1, 0) => "1 external synth isn't",
        (0, 1) => "the Dream hardware layer isn't",
        (0, _) => "Dream hardware layers aren't",
        _ => "external synths aren't",
    })
}

/// Plugins the song names that will not load, and so are not in an export:
/// an instrument's track is silent, an effect's sound passes it by. Both
/// are drawn red. A track playing frozen audio that is up to date does not
/// play its plugins, so they cost the file nothing.
#[must_use]
pub fn missing_plugins(tracks: &[TrackState], tempo: &TempoMap, chords: &ChordMap) -> usize {
    use crate::plugins::is_missing;
    use crate::state::{FxType, InstrumentType};
    tracks
        .iter()
        .filter(|t| !t.frozen.as_ref().is_some_and(|f| f.audio_for(tempo, chords).is_ok()))
        .map(|t| {
            let instrument = matches!(t.instrument_type, Some(InstrumentType::Plugin(id)) if is_missing(id));
            let effects = t.fx_chain.iter().filter(|s| matches!(s.fx_type, FxType::Plugin(id) if is_missing(id)));
            usize::from(instrument) + effects.count()
        })
        .sum()
}

/// The question an audio export asks before it leaves out what is missing
/// — `sounds` from [`missing_sounds`] and `plugins` from
/// [`missing_plugins`] — or `None` when nothing is.
#[must_use]
pub fn missing_question(sounds: usize, plugins: usize) -> Option<String> {
    let them = |n: usize| if n == 1 { "it" } else { "them" };
    let s = |n: usize| if n == 1 { "" } else { "s" };
    match (sounds, plugins) {
        (0, 0) => None,
        (sounds, 0) => Some(format!(
            "{sounds} sound{} missing (drawn red) \u{2014} export with {} silent?  y/n",
            if sounds == 1 { " is" } else { "s are" },
            them(sounds),
        )),
        (0, plugins) => Some(format!(
            "{plugins} plugin{} missing (drawn red) \u{2014} export without {}?  y/n",
            s(plugins),
            them(plugins),
        )),
        (sounds, plugins) => Some(format!(
            "{sounds} sound{}, {plugins} plugin{} missing (red) \u{2014} export anyway?  y/n",
            s(sounds),
            s(plugins),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording that did not load is a missing sound like a pad's.
    #[test]
    fn a_missing_recording_counts_as_a_missing_sound() {
        use crate::state::{AudioClip, AudioTake, Clip};
        let mut track = TrackState::new("vox", 0, true, phosphor_core::project::TrackKind::Audio, Vec::new());
        let take = AudioTake { path: "gone.wav".into(), pcm: None, skip: 0 };
        track.clips = vec![Clip::of_audio(0, 960, AudioClip::of_take(take))];
        assert_eq!(missing_sounds(&[track]), 1);
    }

    /// A plugin that will not load is counted, instrument and effect alike,
    /// unless its track plays frozen audio that is up to date.
    #[test]
    fn a_missing_plugin_counts_unless_its_track_plays_frozen() {
        use crate::plugins::{intern, Origin};
        use std::sync::Arc;
        let id = |name: &str| intern(Origin::Unknown(format!("export-test-{name}")));
        let (synth, verb) = (id("synth"), id("verb"));
        let mut track = TrackState::new("lead", 0, true, phosphor_core::project::TrackKind::Instrument, Vec::new());
        track.instrument_type = Some(crate::state::InstrumentType::Plugin(synth));
        track.fx_chain = vec![crate::state::FxInstance::new(crate::state::FxType::Plugin(verb), Vec::new())];
        let tempo = TempoMap::constant(12_000);
        assert_eq!(missing_plugins(std::slice::from_ref(&track), &tempo, &ChordMap::EMPTY), 2);
        let pcm = phosphor_plugin::sample::SamplePcm { data: vec![0.0; 8], channels: 2, sample_rate: 44_100.0 };
        track.frozen = Some(crate::freeze::Frozen {
            path: "song.samples/freeze/lead.wav".into(),
            pcm: Some(Arc::new(pcm)),
            map: Arc::new(tempo.clone()),
            chords: None,
            sounds_until: 0.0,
            keys: None,
            keys_changed: false,
        });
        assert_eq!(missing_plugins(std::slice::from_ref(&track), &tempo, &ChordMap::EMPTY), 0);
    }

    /// One question for whatever is missing, each short enough for the
    /// smallest screen.
    #[test]
    fn the_missing_question_names_what_is_missing() {
        assert_eq!(missing_question(0, 0), None);
        assert_eq!(
            missing_question(1, 0).as_deref(),
            Some("1 sound is missing (drawn red) \u{2014} export with it silent?  y/n")
        );
        assert_eq!(
            missing_question(0, 2).as_deref(),
            Some("2 plugins missing (drawn red) \u{2014} export without them?  y/n")
        );
        for (sounds, plugins) in [(0, 1), (0, 12), (12, 12), (1, 1)] {
            let question = missing_question(sounds, plugins).unwrap();
            assert!(question.chars().count() <= 60, "{question}");
        }
    }

    /// It opens on export; the bitrate row is there only with an MP3, and
    /// the cursor keeps its row as the bitrate comes and goes. h/l stop at
    /// the ends; Enter goes round.
    #[test]
    fn the_panel_opens_on_export_and_its_rows_follow_the_format() {
        let mut panel = ExportPanel::default();
        panel.open(48_000);
        assert_eq!(panel.row(), Row::Export);
        assert!(!panel.rows().contains(&Row::Bitrate));
        // Past `what` and `files`.
        panel.cursor = 2;
        assert_eq!(panel.row(), Row::Format);
        for _ in 0..3 {
            panel.adjust(1);
        }
        assert_eq!(panel.settings.format, Format::Mp3);
        assert!(panel.rows().contains(&Row::Bitrate));
        assert_eq!(panel.row(), Row::Format);
        panel.move_cursor(1);
        assert_eq!(panel.row(), Row::Bitrate);
        panel.adjust(1);
        assert_eq!(panel.settings.mp3_kbps, 256);
        panel.adjust(-1);
        panel.adjust(-1);
        assert_eq!(panel.settings.mp3_kbps, 320, "h ran past the end");
        panel.cycle();
        panel.cycle();
        panel.cycle();
        panel.cycle();
        assert_eq!(panel.settings.mp3_kbps, 320, "enter did not go round");
    }

    /// A song already at 48 kHz is not offered 48 kHz twice.
    #[test]
    fn the_rate_row_offers_each_rate_once() {
        let mut panel = ExportPanel::default();
        panel.open(48_000);
        panel.cursor = 3;
        assert_eq!(panel.row(), Row::Rate);
        panel.adjust(1);
        assert_eq!(panel.settings.rate, 44_100);
        panel.adjust(1);
        assert_eq!(panel.settings.rate, 44_100, "48 kHz was offered beside the song's own 48");
    }

    #[test]
    fn the_rows_say_what_they_are_set_to() {
        let mut panel = ExportPanel { folder: PathBuf::from("/m"), default_stem: "jam".into(), ..ExportPanel::default() };
        panel.open(44_100);
        panel.settings.what = What::Brace;
        panel.settings.format = Format::WavAndMp3;
        let lines = panel.lines(&ExportView { brace: Some("3-6".into()), stems: 4 });
        assert_eq!(lines[0].2, "loop brace \u{00b7} 3-6");
        assert_eq!(lines[1].2, "one mix");
        assert_eq!(lines[4].2, "the song's \u{00b7} 44.1 kHz");
        // The path is shown the platform's way: a backslash on Windows.
        assert_eq!(lines[5].2, format!("{} + .mp3", PathBuf::from("/m").join("jam.wav").display()));
        assert_eq!(lines.last().unwrap().2, "export");
        let unset = panel.lines(&ExportView { brace: None, stems: 4 });
        assert_eq!(unset[0].2, "loop brace \u{00b7} not set (spc+l)");
        panel.settings.name = Some("mix v1.2".into());
        assert_eq!(panel.target(), PathBuf::from("/m/mix v1.2.wav"));
    }

    /// Stems: the files row says how many, `to` names the folder they go
    /// in, and a MIDI file has no files row at all.
    #[test]
    fn the_stems_row_names_its_files_and_its_folder() {
        let dir = std::env::temp_dir().join(format!("phosphor-stems-panel-{}", std::process::id()));
        let mut panel = ExportPanel { folder: dir.clone(), default_stem: "jam".into(), ..ExportPanel::default() };
        panel.open(44_100);
        panel.cursor = 1;
        assert_eq!(panel.row(), Row::Files);
        panel.cycle();
        assert_eq!(panel.settings.files, Files::Stems);
        let lines = panel.lines(&ExportView { brace: None, stems: 4 });
        assert_eq!(lines[1].2, "stems \u{00b7} 4 + Master.wav");
        assert_eq!(lines[4].2, format!("{}{}", dir.join("jam stems").display(), std::path::MAIN_SEPARATOR));
        panel.settings.format = Format::Midi;
        assert!(!panel.rows().contains(&Row::Files));
        assert!(!panel.settings.stems());
    }

    #[test]
    fn the_warning_counts_every_strip() {
        let mut a = TrackState::new("a", 0, false, phosphor_core::project::TrackKind::Instrument, vec![]);
        a.instrument_type = Some(super::super::InstrumentType::Synth);
        let mut b = a.clone();
        assert_eq!(mix_warning(&[a.clone(), b.clone()]), None);
        a.muted = true;
        b.soloed = true;
        assert_eq!(
            mix_warning(&[a.clone(), b]).as_deref(),
            Some("1 track muted, 1 soloed \u{00b7} the file sounds as you hear it now")
        );
        let mut master = crate::state::initial_tracks().pop().unwrap();
        master.muted = true;
        master.soloed = true; // solo means nothing on a bus
        assert_eq!(
            mix_warning(&[a, master]).as_deref(),
            Some("1 track muted, the master muted \u{00b7} the file sounds as you hear it now")
        );
    }
}
