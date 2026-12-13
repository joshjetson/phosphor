# AGENTS.md

Guidance for coding agents working in this repository. Read this first; the
longer documents it points to are background, not instructions.

Phosphor is a terminal-native DAW in Rust: built-in synthesizers and effects,
a sequencer, a sampler, MIDI controller support, and the Phosphor Deck — a
hardware controller whose firmware and circuit board live here too. It is
published to crates.io as `phosphor-studio` (binary: `phosphor`).

## Layout

| Path | What it is |
|---|---|
| `crates/phosphor-core` | Audio engine, mixer, transport, threads. Real-time code. |
| `crates/phosphor-dsp` | Instruments and effects. Real-time code, **no IO**. |
| `crates/phosphor-midi` | MIDI I/O and controller detection. |
| `crates/phosphor-plugin` | Plugin API traits. |
| `crates/phosphor-app` | Headless application: state, sessions, sequencer, sampler, presets, practice, deck surface, benchmark. Most feature work lands here. |
| `crates/phosphor-tui` | The ratatui frontend. |
| `crates/phosphor-gui` | egui frontend — a stub, but it must still compile. |
| `src/main.rs` | CLI entry point. |
| `firmware/` | Deck firmware for the Raspberry Pi Pico 2. **A separate Cargo workspace** (excluded from the root one). |
| `hardware/deck-pcb` | The deck's circuit board. Excluded from the published crate. |

Current documents: `README.md` (user-facing), `CHANGELOG.md`,
`REBRANDING.md` (status as of v0.3.97), `firmware/README.md`.
`architect.md` is the original plan and is partly out of date (it describes a
`phosphor-ui` trait and a `plugins/` directory that do not exist) — trust the
code over it.

## Commands

These are what CI runs (`.github/workflows/ci.yml`) on Linux, macOS and Windows:

```bash
cargo check --workspace --all-targets
cargo test --workspace
PHOSPHOR_AUDIO_THREADS=1 cargo test -p phosphor-core -p phosphor-app   # single-core engine path
cargo clippy --workspace --all-targets
```

Firmware, from `firmware/`:

```bash
cargo test                                   # deck logic, on the host
cd deck-pico && cargo build --release        # needs target thumbv8m.main-none-eabihf
```

Clippy is not yet a gate (about forty existing lints). Do not add new ones.

On Linux, building needs `pkg-config libasound2-dev libudev-dev
libxkbcommon-dev libwayland-dev libgl1-mesa-dev`.

## Rules that are easy to break

**Real time**
- The audio thread never allocates, never locks and never does IO. Tests
  check this with a counting allocator (`alloc_count` in
  `phosphor-core/src/lib.rs`; similar ones in `phosphor-dsp` and
  `phosphor-tui`) — new audio-path code should get the same kind of test.
- `phosphor-dsp` stays free of IO. File decoding (e.g. WAV via `hound`) lives
  in `phosphor-app`; the audio thread never sees a file.
- Keep the `opt-level = 3` dev profiles for `phosphor-dsp`, `phosphor-core`
  and `dasp` in the root `Cargo.toml`. An unoptimized audio path does not
  glitch — it plays slow, because the transport advances per callback.

**Sound must not change by accident**
- A change made for speed or cleanup to an instrument or effect must leave
  its output bit-identical. Prove it:
  ```bash
  cargo run --release -p phosphor-app --example fingerprint -- save before.txt
  # make the change
  cargo run --release -p phosphor-app --example fingerprint -- check before.txt
  ```
  The file is a local before/after tool, not a golden file — don't commit it.
- Saved sessions must load identically across a change. Compare with
  `cargo run -p phosphor-app --example session_digest -- sessions/*.phos`
  in a worktree of the previous commit and in this one.
- Performance tools: `--example cpu_budget`, `--example tail_cost`, and
  `phosphor --benchmark`. Always run them with `--release`.

**Portability**
- It must build and run on Windows. Find directories through
  `phosphor-app/src/paths.rs`, never through `HOME`.
- No OpenSSL or `native-tls`. `minreq` uses rustls only, so that
  `cargo install phosphor-studio --locked` works on any machine. Check with
  `cargo tree -i openssl-sys` (it should find nothing).
- Tests build the app with audio and MIDI turned off; CI has no devices.
  New tests must do the same.

**The deck**
- `firmware/deck-layout.json` is generated, not hand-edited. After changing
  the deck's controls, run `phosphor --deck-layout > firmware/deck-layout.json`.
  A test fails if it is stale, and the firmware build reads it.
- `crates/phosphor-tui/deck_gaps.txt` lists keys the deck cannot send, with a
  reason. `test_deck_coverage` keeps it true.

**Third-party material**
- Do not add more third-party factory data, trademarked instrument names or
  logos. `REBRANDING.md` explains what already ships and why it is a problem.

## Changelog and releases

- `crates/phosphor-app/CHANGELOG.md` is the real file. The root `CHANGELOG.md`
  is a symlink to it. The app embeds it with `include_str!` to show a "what's
  new" card, so its format is parsed: a `## X.Y.Z — Title` header, a blank
  line, then one paragraph of plain prose for users. No bullet lists, no
  internal detail.
- A release bumps `[workspace.package] version` **and** every internal crate's
  `version` under `[workspace.dependencies]` in the root `Cargo.toml`, then
  updates `Cargo.lock`. The release commit's subject is
  `vX.Y.Z — <the changelog title>`.
- Agents don't cut releases unless asked.

## Writing style

The project writes the way its changelog reads: plain English, from the
user's point of view, saying why.

- Commit subject: what changed, as a user would notice it, not prefixed with
  `feat:`/`fix:` (e.g. "Caps Lock turns the computer keyboard into a MIDI
  keyboard"). Body: the reasoning and anything surprising.
- Code comments explain *why* — the failure that motivated the code, the
  constraint it works within. The comments in `Cargo.toml` and `ci.yml` are
  the model.
- Commit only when asked. Don't commit `sessions/*.phos`, `target/`, or
  editor folders.
