# Building and contributing

[Phosphor](../README.md) › Building and contributing · [All the docs](../README.md#all-the-docs)

This page is for people who want to build Phosphor from its source code, find their way around the
code, or help make it better. It covers how the parts fit together, how to build and test, and the
license.

**On this page**

- [Architecture](#architecture)
- [Building from Source](#building-from-source)
  - [Requirements](#requirements)
  - [Build](#build)
  - [Test](#test)
- [Project Structure](#project-structure)
- [Contributing](#contributing)
- [License](#license)

---

## Architecture

```
                    UI Thread                              Audio Thread
                    ---------                              ------------
                    NavState                               Mixer
                      |                                      |
                      +-- TrackState --Arc<TrackHandle>--> AudioTrack
                      |    muted ---> TrackConfig.muted      |
                      |    soloed --> TrackConfig.soloed      +-- instrument: Box<dyn Plugin>
                      |    volume --> TrackConfig.volume      +-- buf_l / buf_r
                      |    VU <----- TrackHandle.vu <------- +-- per-track VU
                      |
                      +-- MixerCommand --crossbeam--> Mixer.drain_commands()
                           AddTrack                     -> tracks.push()
                           SetInstrument                -> track.instrument = Some(plugin)
                           SetParameter                 -> plugin.set_parameter()

MIDI Controller --midir--> MidiRingSender --SPSC--> MidiRingReceiver
                                                        |
                                                   EngineAudio.process()
                                                        |
                                                   Mixer.process()
                                                        |
                                                   cpal audio callback --> speakers
```

---

## Building from Source

### Requirements

- Rust 1.85+ (install via [rustup](https://rustup.rs))
- System audio libraries:
  - **macOS**: CoreAudio (included with Xcode)
  - **Linux**: ALSA for the DAW itself (`sudo apt install libasound2-dev pkg-config`);
    building the whole workspace also wants the window version's headers
    (`libudev-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`) — the exact
    list CI uses is in `.github/workflows/ci.yml`
  - **Windows**: WASAPI (included)
- MIDI support requires a connected MIDI device (optional)

### Build

```bash
cargo build --release                 # the terminal version
cargo build --release --features gui  # with the optional window (phosphor --gui)
```

### Test

```bash
cargo test --workspace  # about 6,700 tests
```

Run the tests in a debug build: it checks for number overflows that a
release build hides.

---

## Project Structure

```
phosphor/
├── Cargo.toml                 # Workspace root (phosphor-studio on crates.io)
├── src/main.rs                # CLI entry point: every command-line option
├── src/tools.rs               # The song tools: --stems, --loudness, --diff, --versions, --info
├── firmware/                  # The Phosphor Deck's firmware, a workspace of its own
├── sessions/                  # Example .phos files kept with the source; saving goes to <app dir>/sessions/
├── crates/
│   ├── phosphor-core/         # Audio engine, mixer, transport, metronome
│   ├── phosphor-dsp/          # Built-in instruments
│   │   └── src/
│   │       ├── synth.rs       # Phosphor Synth, wavetable/vector (229 patches)
│   │       ├── wavetable/     # The Wavetable: 49 tables, 100 patches, matrix, warps, filters
│   │       ├── dx7.rs         # DX7 FM synthesizer (1,024 voices across 32 banks)
│   │       ├── jupiter.rs     # Jupiter-8 analog poly (64 factory patches)
│   │       ├── odyssey.rs     # ARP Odyssey duophonic (44 patches)
│   │       ├── ladder.rs      # The IR3109 four-pole ladder, shared by the Junos and the Wavetable
│   │       ├── juno/          # The Junos' shared DCO, high-pass, chorus and bender
│   │       │   ├── j60/       # Juno-60 (56 factory patches)
│   │       │   └── j106/      # Juno-106, its firmware modelled (128 factory patches in patches.bin + 512 library patches in library.bin)
│   │       ├── rhodes.rs      # Rhodes tine piano, modal physical model (26 patches)
│   │       ├── organ/         # B3 organ: tonewheels, keys and click, percussion, scanner,
│   │       │                  #   preamp, and the Leslie (leslie/) (28 programs)
│   │       ├── phatty.rs      # Little Phatty mono Moog, morphing oscillators (100 patches)
│   │       ├── prophet6.rs    # Prophet-6 analog poly with poly mod (500 factory programs + 500 library programs)
│   │       ├── p6_programs.bin # The factory programs, from Sequential's SysEx
│   │       ├── teo5.rs        # Oberheim TEO-5, SEM morphing filter + TZFM (256 factory programs)
│   │       ├── teo5_programs.bin # The factory programs, from Oberheim's SysEx
│   │       ├── cs80/          # CS-80: two synths on every key, the ribbon (742 patches in 20 banks)
│   │       ├── sampler/       # Sampler: pads, voices, preview playback
│   │       ├── drum_rack/     # Drum machine (19 kits)
│   │       │   ├── mod.rs     # Shared types, voice, plugin impl
│   │       │   └── racks/     # Per-kit synthesis: 808, 909, 707, 606, 727, CR-78,
│   │       │                  #   LinnDrum, DMX, SDS-V, 777, tsty1-5, Basement
│   │       │                  #   Twelve on the shared sampler_era + room stages,
│   │       │                  #   Platinum Era (platinum/, a file a family) and
│   │       │                  #   Platinum Backline (backline/) on the shared
│   │       │                  #   studio stage (stage.rs), and Lo-Fi (lofi/)
│   │       │                  #   on the same stage, with the modal bank they
│   │       │                  #   share (modal.rs)
│   │       └── oscillator.rs  # Waveform oscillators
│   ├── phosphor-midi/         # MIDI I/O, message parsing, ring buffer
│   ├── phosphor-plugin/       # Plugin trait definitions
│   ├── phosphor-host/         # CLAP and VST3 plugin hosting
│   ├── phosphor-test-plugin/  # Tiny CLAP and VST3 plugins the tests host
│   ├── phosphor-app/          # Shared logic with no drawing: the song state, sessions,
│   │                          #   navigation state (src/state/), help, the tour
│   │   └── src/state/         # Navigation state: NavState, panes, menus (menu.rs
│   │                          #   holds InstrumentType), params, clip view, the ruler
│   ├── phosphor-tui/          # Terminal UI frontend
│   │   └── src/
│   │       ├── app/           # Application logic
│   │       │   ├── mod.rs     # App struct, main loop
│   │       │   ├── keys.rs    # Keyboard event handling
│   │       │   ├── mouse.rs   # Clicks, drags and the wheel
│   │       │   ├── piano_roll.rs  # Note editing, yank/paste
│   │       │   ├── clips.rs   # Clip manipulation (move, stretch, duplicate)
│   │       │   ├── tracks.rs  # Track creation, space actions
│   │       │   ├── transport.rs   # Playback, recording, loop sync
│   │       │   ├── sampler_*.rs   # Pad map, keys mode, trim strip, chop, resampling
│   │       │   ├── delete.rs  # Delete with confirmation
│   │       │   ├── undo_redo.rs   # Undo/redo system
│   │       │   └── session_io.rs  # Save/load .phos files
│   │       ├── ui/            # Rendering
│   │       │   ├── mod.rs     # Layout orchestration
│   │       │   ├── transport/ # The top bar
│   │       │   ├── tracks.rs  # Track rows, clip grid
│   │       │   ├── clip_view.rs   # Piano roll, FX panel, instrument panel
│   │       │   ├── overlays.rs    # Menus, modals, confirmations
│   │       │   └── bottom_bar.rs  # Key hints
│   │       ├── session.rs     # Session file format
│   │       ├── splash.rs      # Animated splash screen
│   │       └── theme.rs       # 17 color themes (more in theme/)
│   └── phosphor-gui/          # The optional window (`--gui`, feature `gui`): the same
│                              #   screen drawn with winit + wgpu, with the glow
├── assets/
│   ├── icon/                  # Phosphor's icon, for the window version
│   ├── macos/make-app.sh      # Makes a Phosphor app for Applications that opens the window
│   └── linux/phosphor.desktop # Adds the window version to a Linux desktop's menus
└── docs/                      # The manual, one page per topic
```

That is ten packages: the `phosphor-studio` root and the nine crates
under `crates/`.

---

## Contributing

Ideas, bug reports and questions are all welcome on
**[the Phosphor Discord](https://discord.gg/jqp2dR6FCN)** — the place for
community discussion, new feature requests, bug reports and sharing what
you've made. Bugs can also go in [GitHub issues](https://github.com/joshjetson/phosphor/issues).

Phosphor uses a modular plugin architecture. The `Plugin` trait in `phosphor-plugin` is the contract for all instruments and effects:

```rust
pub trait Plugin: Send {
    fn info(&self) -> PluginInfo;
    fn init(&mut self, sample_rate: f64, max_buffer_size: usize);
    fn process(&mut self, inputs: &[&[f32]], outputs: &mut [&mut [f32]], midi_events: &[MidiEvent]);
    fn parameter_count(&self) -> usize;
    fn parameter_info(&self, index: usize) -> Option<ParameterInfo>;
    fn get_parameter(&self, index: usize) -> f32;
    fn set_parameter(&mut self, index: usize, value: f32);
    fn reset(&mut self);
}
```

To add a new instrument:

1. Create a struct that implements `Plugin`
2. Add it to `phosphor-dsp` (or your own crate)
3. Add the variant to `InstrumentType` in `phosphor-app/src/state/menu.rs`
4. Wire it into `create_instrument_track()` in `app/tracks.rs`

---

## License

MIT

---

See also: [Instruments](instruments.md) · [Setting up](setup.md) · [Troubleshooting](troubleshooting.md)
