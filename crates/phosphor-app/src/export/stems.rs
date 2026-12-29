//! Stems: every strip that plays into the master as a file of its own,
//! and the mix beside them, from one pass of the renderer.
//!
//! The files are what a mixing engineer or another DAW expects to be
//! handed: each track that plays straight into the master — and each group,
//! as the sum of its tracks through its own strip — after its inserts,
//! fader and pan, dry of its sends; each return as its own file, fed by
//! everyone's sends; and `Master.wav`, the mix exactly as a song export
//! makes it. The stems skip the master's inserts, fader and limiter, so
//! laid side by side at unity they add up to the mix before the master.
//! They all start on the same frame and last as long — the render takes
//! them apart where the mix is summed (`phosphor_core::mixer::Stem`) — so
//! they line up in any DAW.
//!
//! What gets a file is what is heard: a muted strip gets none, and with a
//! solo on, only the soloed tracks (and the returns, which solo leaves
//! audible) do. A strip with nothing to play gets none either; one with
//! music that renders silent still does, so a silent file says something
//! is wrong rather than a missing one hiding it.
//!
//! Every file goes into a `.part` folder and the folder takes its name
//! only when they are all whole ([`crate::audio_file::PartDir`]): a
//! cancel leaves nothing. An existing folder is never replaced — the next
//! free name is used, and the panel shows it first.

use std::path::{Path, PathBuf};

use phosphor_core::mixer::Stem;
use phosphor_core::project::TrackKind;

use super::{close, commit, shown, Failed, Kind, Report, Target};
use crate::audio_file::{sync_folder, Depth, PartDir};
use crate::render::{self, Progress, Stopped};
use crate::state::groups::heard;
use crate::state::{NavState, TrackState};

/// What the mix's own file in a stems folder is called.
pub const MASTER: &str = "Master";

/// One file of a stems export besides the mix: the strip, and the name
/// its file goes by, without an extension.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StemFile {
    pub stem: Stem,
    pub name: String,
}

/// Whether a strip has anything to play: a clip that sounds, a pattern
/// chain that runs, or frozen audio. An external synth's notes sound in
/// the room, never in a render — the export asks about that before it
/// starts — so its strip would only ever be a silent file.
fn has_music(track: &TrackState) -> bool {
    track.external_out().is_none()
        && (track.clips.iter().any(crate::state::Clip::sounds)
            || track.sequencer.as_deref().is_some_and(crate::sequencer::SequencerState::is_playing)
            || track.frozen.is_some())
}

/// The stems of the song `nav` holds, in the order of its rows: every
/// track and group that plays into the master and is heard, with music
/// to play, numbered `01`, `02`… among them; then every return that is
/// heard and fed, by its letter.
#[must_use]
pub fn plan(nav: &NavState) -> Vec<StemFile> {
    let tracks = &nav.tracks;
    // Whether the strip at `row` makes a sound of its own to render. A
    // group's music is its tracks'.
    let plays = |row: usize| {
        let track = &tracks[row];
        match (track.kind, track.mixer_id) {
            (TrackKind::Instrument | TrackKind::Audio, _) => has_music(track),
            (TrackKind::Group, Some(id)) => tracks[row + 1..].iter().take_while(|t| t.group == Some(id)).any(has_music),
            _ => false,
        }
    };
    let mut files = Vec::new();
    for (row, track) in tracks.iter().enumerate() {
        let Some(id) = track.mixer_id else { continue };
        // A grouped track is in its group's file.
        let music = track.group.is_none() && plays(row);
        if music && heard(tracks, row) {
            let number = files.len() + 1;
            files.push(StemFile { stem: Stem::Strip(id), name: format!("{number:02} {}", file_name(&track.name)) });
        }
    }
    for (row, slot) in nav.returns() {
        // Fed by something heard that plays: a return only muted tracks,
        // or tracks with nothing to render, send to is silent, and a
        // silent file of it would only puzzle.
        let fed = tracks
            .iter()
            .enumerate()
            .any(|(feeder, t)| crate::state::returns::feeds(t, slot) && heard(tracks, feeder) && plays(feeder));
        if tracks[row].muted || !fed {
            continue;
        }
        let letter = nav.return_letter(slot).unwrap_or('?');
        let name = nav.return_name(slot).unwrap_or_default();
        files.push(StemFile { stem: Stem::Return(slot.index()), name: format!("{letter} {}", file_name(&name)) });
    }
    files
}

/// A strip's name as a file's: safe on every file system, and never
/// empty.
fn file_name(name: &str) -> String {
    let safe = crate::paths::file_safe(name);
    if safe.is_empty() { "track".into() } else { safe }
}

/// The folder an export named `name` puts its stems in, inside `folder`:
/// `<name> stems`, or `<name> stems 2` and on when that is taken — a folder
/// is never replaced, nor one being written.
#[must_use]
pub fn folder_for(folder: &Path, name: &str) -> PathBuf {
    let taken = |at: &Path| at.exists() || crate::audio_file::part_path(at).exists();
    let first = folder.join(format!("{name} stems"));
    if !taken(&first) {
        return first;
    }
    (2..1000).map(|n| folder.join(format!("{name} stems {n}"))).find(|at| !taken(at)).unwrap_or(first)
}

/// Whether `name` is a stems folder's `.part`, as [`folder_for`] and
/// [`crate::audio_file::PartDir`] make one: `jam stems.part`,
/// `jam stems 2.part`.
fn is_stems_part(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".part") else { return false };
    stem.ends_with(" stems")
        || stem.rsplit_once(" stems ").is_some_and(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A stems export a crash cut short leaves its `.part` folder: those in
/// `folder` last written before `before` are taken away, whole. Never one
/// written since — another run's, still going — and never a folder named
/// otherwise. Answers how many went.
pub fn sweep_stale_parts(folder: &Path, before: std::time::SystemTime) -> usize {
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let stale = |dir: &Path| {
        // The newest of the folder and what is in it: a stem still being
        // written is touched every block.
        let inside = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| modified(&e.path()));
        inside.chain(modified(dir)).max().is_some_and(|newest| newest < before)
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()).is_some_and(is_stems_part))
        .filter(|p| stale(p))
        .filter(|p| std::fs::remove_dir_all(p).is_ok())
        .count()
}

/// The one line the panel and the result card say about the master.
pub const SKIPS_MASTER: &str = "stems skip the master chain \u{00b7} Master.wav has it";

/// The line the panel shows when a solo decides what gets a file, or
/// `None` when nothing is soloed.
#[must_use]
pub fn solo_note(tracks: &[TrackState]) -> Option<String> {
    let soloed = tracks.iter().filter(|t| !t.is_bus() && t.soloed).count();
    (soloed > 0).then(|| format!("{soloed} soloed \u{00b7} only they get stems"))
}

/// What a stems export made, for its result card.
#[derive(Debug, Clone, PartialEq)]
pub struct Made {
    /// Files beside the mix.
    pub count: usize,
    /// The bar they all start on, counting from one.
    pub first_bar: i64,
    /// Stems that went over full scale in a format that cannot hold it:
    /// the name and how far over, in dB.
    pub clipped: Vec<(String, f32)>,
}

impl Made {
    /// The card's lines after the folder's: how many, how long, the mix's
    /// numbers, the master, and any stem that clipped.
    #[must_use]
    pub fn lines(&self, length: String, mix: String) -> Vec<String> {
        let s = if self.count == 1 { "" } else { "s" };
        let mut lines = vec![
            format!("{} stem{s} + Master.wav", self.count),
            format!("{length} \u{00b7} all start at bar {}, same length", self.first_bar),
            format!("Master.wav \u{00b7} {mix}"),
            SKIPS_MASTER.to_string(),
        ];
        lines.extend(self.clipped.iter().map(|(name, over)| {
            format!("{name} clips (+{over:.1} dB) \u{00b7} use wav float or turn it down")
        }));
        lines
    }
}

impl super::Job {
    /// This export as stems: `files` beside the mix, all into `folder`
    /// (see [`folder_for`]), in the format the settings chose.
    #[must_use]
    pub fn with_stems(mut self, files: Vec<StemFile>, folder: PathBuf) -> Self {
        self.stems = Some((files, folder));
        self
    }

    /// The files of `name` in `dir`, one for each the format writes.
    fn targets_in(&self, dir: &Path, name: &str) -> Vec<Target> {
        self.targets
            .iter()
            .map(|t| {
                let ext = if t.kind == Kind::Mp3 { "mp3" } else { "wav" };
                Target { path: super::with_audio_extension(&dir.join(name), ext), kind: t.kind }
            })
            .collect()
    }

    /// Render the mix and `files` in one pass into `folder`, through its
    /// `.part` folder: nothing is there unless all of it is.
    pub(super) fn run_stems(&self, files: &[StemFile], folder: &Path, progress: &Progress) -> Result<Report, Failed> {
        self.preflight(Some(folder))?;
        let dir = PartDir::create(folder).map_err(|e| shown(folder, e))?;
        // The mix first, then each stem, as `render_stems` hands them over.
        let names: Vec<&str> = std::iter::once(MASTER).chain(files.iter().map(|f| f.name.as_str())).collect();
        let targets: Vec<Vec<Target>> = names.iter().map(|name| self.targets_in(dir.path(), name)).collect();
        let mut sinks = Vec::with_capacity(names.len());
        for (set, name) in targets.iter().zip(&names) {
            sinks.push(self.open(set, name)?);
        }
        let stems: Vec<Stem> = files.iter().map(|f| f.stem).collect();
        let mut meter = phosphor_dsp::meter::LoudnessMeter::new(self.rate);
        let mut peaks = vec![0.0f32; files.len()];
        let mut both = Vec::with_capacity(render::BLOCK * 2);
        // Which file refused a block, so the sentence names it.
        let mut refused = (0, 0);
        let rendered = render::render_stems(&self.song, self.span, self.rate, self.threads, &stems, progress, |block| {
            meter.feed(block.mix);
            for (index, set) in sinks.iter_mut().enumerate() {
                let samples = if index == 0 {
                    block.mix
                } else {
                    let (left, right) = block.stem(index - 1);
                    both.clear();
                    both.extend(left.iter().zip(right).flat_map(|(&l, &r)| [l, r]));
                    peaks[index - 1] = peaks[index - 1].max(phosphor_dsp::meter::peak(&both));
                    &both
                };
                for (at, sink) in set.iter_mut().enumerate() {
                    refused = (index, at);
                    sink.write(samples)?;
                }
            }
            Ok(())
        });
        let rendered = match rendered {
            Ok(rendered) => rendered,
            Err(Stopped::Cancelled) => return Err(Failed::Cancelled),
            Err(Stopped::Sink(e)) => return Err(shown(&targets[refused.0][refused.1].path, e)),
        };
        let mut closed = Vec::new();
        for (set, targets) in sinks.into_iter().zip(&targets) {
            closed.extend(close(set, targets)?);
        }
        commit(closed)?;
        let made = dir.commit().map_err(|e| shown(folder, e))?;
        sync_folder(&made);
        if let Some(parent) = made.parent() {
            sync_folder(parent);
        }
        // A format that holds full scale and no more: a stem past it is
        // clipped in its file — said, with what to do about it.
        let fixed = self.targets.iter().any(|t| t.kind != Kind::Wav(Depth::Float32));
        let clipped = files
            .iter()
            .zip(&peaks)
            .filter(|(_, &peak)| fixed && peak > 1.0)
            .map(|(file, &peak)| (file.name.clone(), 20.0 * peak.log10()))
            .collect();
        Ok(Report {
            paths: vec![made],
            seconds: rendered.frames as f64 / f64::from(self.rate),
            peak_db: phosphor_dsp::meter::db_of(meter.peak()),
            lufs: meter.integrated(),
            tail_cut: rendered.tail_cut,
            midi: None,
            stems: Some(Made { count: files.len(), first_bar: self.song.tempo.bar_at(self.span.start) + 1, clipped }),
        })
    }
}

#[cfg(test)]
mod tests;
