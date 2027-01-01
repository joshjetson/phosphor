use anyhow::Result;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "phosphor", about = "A terminal & graphical DAW", version)]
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
    /// --export, the rate the file is rendered at (8000 to 192000).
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

    /// Internal: list the plugins in one CLAP or VST3 file and exit. Phosphor
    /// runs itself this way to scan, so a plugin that crashes while it is
    /// being looked at takes down only the scan of that one file.
    #[arg(long, hide = true, requires = "format")]
    scan_plugin: Option<std::path::PathBuf>,

    /// Internal: with --scan-plugin, `clap` or `vst3`.
    #[arg(long, hide = true, requires = "scan_plugin")]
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

    if let Some(paths) = cli.export.as_deref() {
        export(&paths[0], &paths[1], cli.range.as_deref() == Some("loop"), cli.sample_rate);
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

/// `--export`: render, say how it went, and exit — 130 for Ctrl+C, the
/// shell's own number for an interrupt, after the render has taken its
/// `.part` file with it.
fn export(session: &std::path::Path, out: &std::path::Path, brace: bool, rate: Option<u32>) -> ! {
    use phosphor_app::export::headless::{self, Request, Stopped};
    use std::io::{IsTerminal, Write};

    let progress = std::sync::Arc::new(phosphor_app::render::Progress::default());
    // The first Ctrl+C asks the render to stop, which takes its `.part`
    // with it; a second one, while the flag is already up — a load that
    // will not finish, say — ends the process outright. The order is what
    // makes it so: the conditional exit is checked before the flag is set.
    #[cfg(unix)]
    {
        use signal_hook::{consts::SIGINT, flag};
        let _ = flag::register_conditional_shutdown(SIGINT, 130, progress.cancel.clone());
        let _ = flag::register(SIGINT, progress.cancel.clone());
    }
    // `\r` and clear-to-end so each line replaces the last; the empty line
    // the export ends with clears it, so the summary starts clean.
    let show = |line: &str| {
        let mut err = std::io::stderr();
        let _ = write!(err, "\r{line}\x1b[K");
        let _ = err.flush();
    };
    let shown: Option<&(dyn Fn(&str) + Sync)> = if std::io::stderr().is_terminal() { Some(&show) } else { None };
    let request = Request { session, out, brace, rate };
    match headless::export(&request, &progress, |line| println!("{line}"), shown) {
        Ok(()) => std::process::exit(0),
        Err(Stopped::Cancelled) => {
            eprintln!("export cancelled \u{00b7} nothing written");
            std::process::exit(130)
        }
        Err(Stopped::Refused(message)) => {
            eprintln!("{message}");
            std::process::exit(1)
        }
    }
}
