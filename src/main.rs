mod tools;

use anyhow::Result;
use clap::Parser;

#[derive(Parser, Debug)]
// `--version` is its own flag here rather than clap's, so it can also take
// the number of a kept version for `--diff`.
#[command(name = "phosphor", about = "A terminal & graphical DAW", disable_version_flag = true)]
// One job a run: two would leave one of them silently undone.
#[command(group(clap::ArgGroup::new("tool").args(["export", "stems", "loudness", "diff", "versions", "info"]).multiple(false)))]
struct Cli {
    /// Launch the TUI frontend (default)
    #[arg(long, conflicts_with = "gui")]
    tui: bool,

    /// Open the same interface in a window of its own instead of the
    /// terminal (a build with the window: --features gui)
    #[arg(long, conflicts_with = "tui")]
    gui: bool,

    /// Request an audio block size in samples (lower = less latency, more
    /// CPU). Left alone, the device chooses. Clamped to what it will accept.
    #[arg(long)]
    buffer_size: Option<u32>,

    /// Request a sample rate in Hz. Left alone, phosphor runs at whatever the
    /// device is already set to rather than changing it. If the device does
    /// not offer the rate asked for, its own is adopted and reported. With
    /// --export or --stems, the rate the files are rendered at (8000 to 192000).
    #[arg(long)]
    sample_rate: Option<u32>,

    /// Disable audio output; time still runs, silently (useful for UI development)
    #[arg(long)]
    no_audio: bool,

    /// Disable MIDI input
    #[arg(long)]
    no_midi: bool,

    /// Leave the mouse to the terminal for this run (Space M turns it off
    /// for good)
    #[arg(long)]
    no_mouse: bool,

    /// Print the sound devices this computer has — inputs and outputs, their
    /// channels and rates — then exit. Opens none of them. Choose one in
    /// Phosphor on the audio setup card (Space+G, then i or O).
    #[arg(long)]
    list_devices: bool,

    /// Print the Phosphor Deck's control layout as JSON — every control and
    /// the MIDI message it sends — for building the deck's firmware, then exit.
    #[arg(long)]
    deck_layout: bool,

    /// Time how fast this computer makes Phosphor's sound — a busy song
    /// through the real engine, on one core and on all of them — say whether
    /// it keeps up, then exit. Takes about half a minute.
    #[arg(long)]
    benchmark: bool,

    /// Render a session to an audio file and exit: `--export song.phos
    /// song.wav` (or `.mp3`, or `.mid` for the notes as a MIDI file).
    /// Replaces OUT if it exists. Renders at the rate
    /// saved with the song, else 48 kHz; --sample-rate overrides. .mp3 uses
    /// the song's saved bitrate. Ctrl+C stops it and writes nothing.
    #[arg(long, num_args = 2, value_names = ["SESSION", "OUT"])]
    export: Option<Vec<std::path::PathBuf>>,

    /// With --export: `loop` exports the loop brace instead of the song.
    #[arg(long, requires = "export", value_parser = ["song", "loop"])]
    range: Option<String>,

    /// Render every track, group and return of a session to a file of its
    /// own, beside the full mix, and exit: `--stems song.phos` writes a
    /// `song stems` folder (`01 drums.wav`, `A rvb.wav`, `Master.wav`),
    /// all the same length from the same first frame, as the export
    /// panel's stems. Muted strips get none; with a solo, only the soloed.
    /// A folder already there is never replaced. Ctrl+C writes nothing.
    #[arg(long, value_name = "SESSION", help_heading = "Song tools")]
    stems: Option<std::path::PathBuf>,

    /// With --stems: the folder to make the stems folder in (default: here).
    #[arg(long, value_name = "DIR", requires = "stems", help_heading = "Song tools")]
    out: Option<std::path::PathBuf>,

    /// How loud a session (rendered as --export renders it, nothing
    /// written) or a .wav / .mp3 is: integrated LUFS, short-term max, true
    /// peak, loudness range, and what Spotify, Apple Music, YouTube, Tidal
    /// and Amazon will do to it.
    #[arg(long, value_name = "SONG_OR_FILE", help_heading = "Song tools")]
    loudness: Option<std::path::PathBuf>,

    /// What changed between two saves of a song, in plain words, strip by
    /// strip: `--diff old.phos new.phos`, or `--diff song.phos --version 2`
    /// to compare a kept version with the song as saved. Exits as diff
    /// does: 0 the same, 1 different, 2 a song that would not read.
    #[arg(long, num_args = 1..=2, value_names = ["BEFORE", "AFTER"], help_heading = "Song tools")]
    diff: Option<Vec<std::path::PathBuf>>,

    /// Print the version and exit. With --diff SONG: compare kept version
    /// N (1 is the newest, as --versions numbers them) with the song.
    #[arg(long, short = 'V', num_args = 0..=1, value_name = "N")]
    version: Option<Option<usize>>,

    /// List the versions Phosphor kept of a song, newest first, numbered
    /// for --diff --version. The numbers move down one as each new version
    /// is kept.
    #[arg(long, value_name = "SESSION", help_heading = "Song tools")]
    versions: Option<std::path::PathBuf>,

    /// A song at a glance: length, tempo, key, sections, every strip and
    /// what plays on it, and whether its sample files and plugins are all
    /// on this computer.
    #[arg(long, value_name = "SESSION", help_heading = "Song tools")]
    info: Option<std::path::PathBuf>,

    /// With --loudness, --diff, --versions or --info: print JSON for a
    /// script instead of words.
    #[arg(long, help_heading = "Song tools")]
    json: bool,

    /// Internal: list the plugins in one CLAP or VST3 file and exit. Phosphor
    /// runs itself this way to scan, so a plugin that crashes while it is
    /// being looked at takes down only the scan of that one file.
    #[arg(long, hide = true, requires = "format")]
    scan_plugin: Option<std::path::PathBuf>,

    /// With --stems: wav24, wav16, float or mp3 (default: the song's WAV
    /// depth, else wav24).
    // Also --scan-plugin's `clap` or `vst3`: one flag, as clap needs a
    // name to be one argument.
    #[arg(long, value_name = "FORMAT", help_heading = "Song tools")]
    format: Option<String>,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if let (Some(path), Some(format)) = (&cli.scan_plugin, &cli.format) {
        std::process::exit(phosphor_app::plugins::host::scan::child::run(format, path));
    }

    if cli.list_devices {
        use phosphor_core::devices::AudioDevices;
        print!("{}", phosphor_core::devices::SystemDevices.list().listing());
        return Ok(());
    }

    if cli.deck_layout {
        println!("{}", phosphor_app::surface::layout::layout_json());
        return Ok(());
    }

    if cli.version == Some(None) && cli.diff.is_none() {
        println!("phosphor {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    if let Some(paths) = cli.export.as_deref() {
        std::process::exit(tools::export(&paths[0], &paths[1], cli.range.as_deref() == Some("loop"), cli.sample_rate));
    }

    if let Some(code) = tools::run(&cli) {
        std::process::exit(code);
    }

    if cli.benchmark {
        phosphor_app::benchmark::run(|line| println!("{line}"));
        return Ok(());
    }

    // A request, not a configuration: both halves are optional and both are
    // usually empty. What the engine runs at is settled against the device,
    // not here — see `phosphor_core::AudioRequest`.
    let request = phosphor_core::AudioRequest {
        buffer_size: cli.buffer_size,
        sample_rate: cli.sample_rate,
    };

    // Suppress all tracing output to stderr so it doesn't bleed into the
    // splash screen or the terminal UI — nor into the terminal a window was
    // started from. Debug logging goes to phosphor_debug.log via the
    // debug_log module.
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::new("off"))
        .init();

    if cli.gui {
        return window(request, &cli);
    }
    phosphor_tui::run(request, !cli.no_audio, !cli.no_midi, !cli.no_mouse)
}

/// `--gui`: the same interface in a window of its own.
#[cfg(feature = "gui")]
fn window(request: phosphor_core::AudioRequest, cli: &Cli) -> Result<()> {
    phosphor_gui::run(request, !cli.no_audio, !cli.no_midi, !cli.no_mouse)
}

/// `--gui` in a build without the window: say how to get one, and that
/// plain `phosphor` is the terminal version, which this build has.
#[cfg(not(feature = "gui"))]
fn window(_request: phosphor_core::AudioRequest, _cli: &Cli) -> Result<()> {
    eprintln!("{NO_WINDOW}");
    std::process::exit(2)
}

#[cfg(not(feature = "gui"))]
const NO_WINDOW: &str = "this build has no window \u{b7} run `phosphor` for the terminal version, \
or reinstall with the window: cargo install phosphor-studio --locked --features gui";
