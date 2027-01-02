# Setup: MIDI, keyboards, themes and settings

[Phosphor](../README.md) › Setup: MIDI, keyboards, themes and settings · [All the docs](../README.md#all-the-docs)

This page covers getting Phosphor set up the way you like it: plugging in MIDI gear, playing
with your computer keyboard, teaching it your knobs and pads, picking a theme, and the options
you can start it with.

**On this page**

- [Plugging in MIDI gear](#plugging-in-midi-gear)
- [Pressing a key harder — poly aftertouch](#pressing-a-key-harder--poly-aftertouch)
- [Play your computer keyboard — Ctrl+K](#play-your-computer-keyboard--ctrlk)
- [Teaching it your knobs and pads — MIDI learn (M)](#teaching-it-your-knobs-and-pads--midi-learn-m)
- [Themes](#themes)
  - [High contrast](#high-contrast)
  - [What you changed lights up](#what-you-changed-lights-up)
- [Configuration](#configuration)
  - [CLI Options](#cli-options)
  - [Using every core](#using-every-core)
  - [Debug Logging](#debug-logging)
  - [Theme Persistence](#theme-persistence)
- [Window version (optional)](#window-version-optional)

---

## Plugging in MIDI gear

Plug in as many MIDI keyboards and controllers as you like — Phosphor
listens to all of them at once. You can plug one in or pull it out while
Phosphor is running: within a couple of seconds the bottom bar says
`MIDI: <name> connected` (or `unplugged`), and it just works. Nothing to set
up, no restart.

**A keyboard heard twice.** If your keyboard is plugged in by USB and its
MIDI OUT is also cabled into your audio interface, every note arrives
twice, a millisecond apart. After the first three notes show the
pattern, Phosphor keeps the first and drops the copy, so you hear and
record each note once (those first notes are recorded once too). Two
controllers you play at the same time are never thinned, nor are learned
knobs and pads, nor the Phosphor Deck. The first time it happens the bar
says which port repeats which, e.g. `MIDI: UMC404HD repeats Carbon49 ·
copies ignored`. To stop the doubling at its source, unplug the extra MIDI
cable or turn off the keyboard's MIDI out.

---

## Pressing a key harder — poly aftertouch

Some keyboards send how hard you press *each* key while it is held (poly
aftertouch, or poly pressure). Phosphor keeps it:

- **Live**, it goes to the armed track's instrument, for that key's note
  alone. CLAP and VST3 plugins hear it as their own per-note pressure.
- **Recorded**, it is part of the note it pressed. Move, copy, transpose,
  quantize or stretch the note and its pressure goes with it; delete the
  note and its pressure goes too. Pressure with no note held is dropped.
- **To see or draw it**, press `A` in the piano roll and `]` to the last
  lane, `poly at`. It shows the note on the cursor's row: `k`/`j` draw,
  `d` clears a point, `r` ramps. `X` clears it with the other controllers.
- It saves with the song and goes in and out of MIDI files.

Phosphor's own instruments don't use it yet (their real hardware had
channel aftertouch at most), so they play on unchanged. The computer
keyboard can't send it.

## Play your computer keyboard — `Ctrl+K`

No MIDI keyboard to hand? Press `Ctrl+K` from anywhere and the letters play
the selected instrument track, the same way a MIDI keyboard would. The
bottom bar says `-- KEYS --`.

```
 w e   t y u   o p        the black keys
a s d f g h j k l ; '     the white keys, a is middle C (C4)
```

- `z` / `x` move an octave down / up, `c` / `v` step the velocity
  (1, 20, 40, 60, 80, 100, 127 — it starts at 100).
- Record, keep (`Space` then capital `K`) and step-record work just as with a MIDI
  keyboard. `u` is a note here, so `Backspace` undoes. The track you
  picked with `Enter` records, wherever the cursor is looking (the bar
  says `rec on · records bass`); if it isn't armed, the armed track
  under the cursor records instead. With nothing armed, the record
  switch says so.
- `↑` / `↓` pick the previous / next track, and the keys play that one.
  `Space`, `Tab`, `+` / `-`, `Ctrl+S` still do what they always do; every
  other letter is a note or nothing.
- `Esc` (or `Ctrl+K` again) leaves.

Chords and held notes need a terminal that says when a key comes back up:
kitty, Ghostty, WezTerm, iTerm2, foot, or Windows. In other terminals it
plays one note at a time, held while the key repeats, and the bar says
`mono`.

Notes are small letters, so with caps lock on the keys play nothing.

Not a QWERTY keyboard? On macOS and Windows there is nothing to do: each
time you press `Ctrl+K` Phosphor asks the system which layout you type with
and puts the notes under the same fingers, so on AZERTY C is `q`. A key that
types nothing by itself (an accent waiting for its letter) has no note.

On Linux, over SSH, or to lay the keys out your own way, press `r` in the
mode (on a layout where `r` is a note, the key where QWERTY has it) and tap
your keys as the bar asks: the eighteen notes from C upwards, then octave down and up, velocity
down and up — the keys where QWERTY's `z` `x` `c` `v` are. `Backspace` takes
a tap back, `Esc` calls it off. Phosphor remembers them on this computer;
`r` again learns them anew. Learned keys are used instead of the system's.

Over SSH, notes can land a little early or late; record quantize (in the
piano roll's `[settings]` tab) tidies a take.

---

## Teaching it your knobs and pads — MIDI learn (`M`)

Any controller works, not only the Phosphor Deck: an Akai MPK mini, an
Arturia MiniLab, a Novation Launchkey, the cheap no-name box from the bottom
of the drawer. Tell Phosphor what each knob does:

1. Point at a control — a row on the instrument panel, a track's `vol`, `pan`
   or `snd`, or `rec` / `loop` / `met` on the transport pane.
2. Press `M`. The bottom bar says *move a knob or press a pad on your
   controller…*
3. Move a knob (or press a pad). The bar says what it learned, for example
   `CC 74 on MiniLab → Prophet-6 cutoff`. `Esc` instead calls it off.

`Space` then small `c` opens the **midi map**: everything that can be learned and what
does it. Play / pause, stop and next / previous track are taught from here —
put the cursor on the row, press `Enter`, press a pad. `d` forgets a row
(it asks first).

How learned controls behave:

- **They follow you.** A knob moves the selected track, whichever it is.
- **One knob, a job per instrument.** Teach the same knob cutoff on the
  Prophet-6 and tone on the Rhodes, and it does the right one on each. On an
  instrument you have not taught it, it moves the control in the same place
  on the panel as the last one it learned.
- **No jumps.** A knob that is not where the value is does nothing until you
  turn it past the value; then it takes over. The bottom bar says which way
  to turn.
- **Endless encoders just work** — Phosphor spots them after a click or two
  and steps instead.
- **Pads are buttons**, so they can only learn the switches.
- **Same undo as the keys.** A sweep of a knob is one `u`.
- A learned knob no longer reaches the instrument as its raw MIDI message.
  Everything you have not taught — the keys, the mod wheel, the sustain
  pedal — plays exactly as before.

What you teach is kept for this computer in `<app dir>/midi-map.json`, not in
your songs. The Phosphor Deck is never learned from; its controls already
mean something.

---

## Themes

17 built-in color themes, cycle with `Space+v`:

| Theme | Description |
|-------|-------------|
| **Phosphor** | Original solarized-dark blue-teal (default) |
| **SpaceVim** | Charcoal background with bright gold accents |
| **Gruvbox** | Warm retro browns and oranges |
| **Midnight** | Deep navy with cool blue and violet |
| **Dracula** | Classic purple/pink/cyan dark theme |
| **Nord** | Arctic polar night with frost blue/teal |
| **Jellybean** | True black with soft pastel accents |
| **Catppuccin** | Mocha variant with mauve/pink/sky pastels |
| **SpaceVim2** | Authentic SpaceVim colorscheme (from SpaceVim.vim) |
| **Koehler** | Vim's classic high-contrast scheme: bright primaries on black |
| **SynthWave** | Neon pink, cyan and yellow on deep purple, after SynthWave '84 |
| **Contrast Dark** | High contrast: white on pure black, strong colours |
| **Contrast Light** | High contrast: black on white, deep colours |
| **Console** | A vintage mixing desk: VU amber and cream on brown-black |
| **Scope** | An oscilloscope: phosphor green with amber highlights |
| **Paper** | A studio spec sheet: black and grey ink on off-white paper, one orange-red only for what is playing |
| **Manila** | An old school folder: rust and sepia ink on mustard card |

Theme choice is saved to `<app dir>/config.json` and persists across sessions.

### High contrast

Every theme is built to be read. In all seventeen, every word on the screen
— names, values, hints, the hint bar, the idle `● rec` — is at least 4.5
times brighter or darker than what is behind it, and every line, meter,
note and lit key at least 3 times: the WCAG AA standard. Things that are
faded on purpose — a muted track's name, a muted note — stay at 3 times,
and grid dots stay faint but visible. A test keeps every theme that way.

If the screen is still hard to read — bright room, tired eyes, low vision
— pick **Contrast Dark** or **Contrast Light** (or **Koehler**): they go
further, with white or black words and the strongest colours.

Press `Space` then `v` until the bottom bar says the one you want; it is
remembered next time.

### What you changed lights up

Turn a knob, move a fader, toggle a step, or undo: the value that changed
glows in the theme's amber for a moment (150 ms) and fades. You see what
moved even while you were watching the curve. Holding a key down keeps it
lit until you let go. Nothing lights on its own while the song plays. Only
your own changes do.

---

## Configuration

### CLI Options

```
phosphor [OPTIONS]

Options:
    --tui                 Launch TUI frontend (default)
    --gui                 The same screen in a window of its own (a build with
                          the window — see Window version below)
    --buffer-size <N>     Request an audio block size in samples
    --sample-rate <N>     Request a sample rate in Hz
    --no-audio            Disable audio output (time still runs, silently)
    --no-midi             Disable MIDI input
    --no-mouse            Leave the mouse to the terminal for this run
    --export <SESSION> <OUT>
                          Render a session to OUT (.wav, .mp3, or .mid for the notes) and exit
    --range <song|loop>   With --export: the whole song (default) or the loop brace
    --benchmark           Time how fast this computer makes Phosphor's sound, and exit
    --list-devices        Print the inputs and outputs (channels, rate), and exit
    --deck-layout         Print the Phosphor Deck's controls as JSON (for its firmware), and exit
    -h, --help            Print help
    -V, --version         Print version

Song tools (see Command-line tools):
    --stems <SESSION>     Every track, group and return as its own file
    --out <DIR>           With --stems: where the stems folder goes
    --format <FORMAT>     With --stems: wav24, wav16, float or mp3
    --loudness <SONG_OR_FILE>
                          LUFS, true peak, loudness range, and each service's verdict
    --diff <BEFORE> [AFTER]
                          What changed between two saves (or with --version N)
    --versions <SESSION>  The versions Phosphor kept, newest first
    --info <SESSION>      A song at a glance, missing files in red
    --json                With the four above: JSON for a script
```

The song tools are explained in [Command-line tools](command-line.md).

`--buffer-size` and `--sample-rate` have no defaults on purpose. Left off,
phosphor renders natively at whatever the output device is already set to. Pin
a rate the hardware is not at and the platform quietly inserts a sample-rate
converter in the output path — on macOS the HAL resamples between the audio
unit and the device — so you get conversion artifacts and added latency with
nothing on screen to say so. Ask for a rate and it is used if the device offers
it; if not, the device's own is adopted and the difference is reported on the
status bar rather than left to be discovered by ear. `--no-audio` has no device
to follow and runs at 44100 / 64.

### Using every core

Phosphor spreads its tracks over all your computer's cores, so a song with
many instruments and effects plays without dropouts on a modest machine.
It sounds exactly the same however many cores it uses. To run everything on
one core — for comparison, or to rule it out when chasing a problem — set
`PHOSPHOR_AUDIO_THREADS=1`.

Nothing that is silent costs anything to speak of. An instrument with no
note sounding, or an effect whose tail has died away completely, rests: it
is not run again until a note, a knob, a lane or some sound reaches it, and
then it plays exactly what it would have played had it kept running, to the
sample. So a big song left stopped barely touches the computer, and a
sparse one costs only what is sounding. A reverb or a delay rests only once
its tail is truly gone, which can take some seconds after the last note; an
effect that makes sound on its own, such as tape hiss, never rests. Plugins
rest when they say they may (CLAP's sleep); VST3 plugins always run.
Resting changes nothing you hear, to the bit: one busy test song, sitting
stopped, went from a whole core to a sixth of one.

The screen rests too. Phosphor redraws only when something on it can
change: with a song open and nothing playing, drawing the screen takes
well under 1% of a core (it used to take 7–12%) and writes almost nothing
to the terminal — longer battery on a laptop,
more room on a Raspberry Pi. Playing still draws every frame, meters still
fall away when you stop, and an armed track's input meter still jumps the
moment you make a sound.

On Linux, Phosphor asks for real-time scheduling so other programs cannot
delay the audio. The system only grants it if you have permission: add
yourself to the `audio` group, or give that group a real-time limit (most
audio-focused distributions already do). Without it Phosphor still runs, at
normal priority, and says so once in the debug log. macOS and Windows need
nothing.

### Debug Logging

```bash
PHOSPHOR_DEBUG=1 cargo run --release
```

Creates `phosphor_debug.log` with timestamped user actions and system responses. Includes a panic handler that captures full backtraces to the log.

It is written to the working directory when that is writable, otherwise to the
application directory, otherwise to the system temp directory; if none of those
will take it, phosphor says so on stderr and carries on without a log. The file
is capped at 8 MB and starts over rather than growing without bound.

### Theme Persistence

Theme selection is saved to `<app dir>/config.json` and automatically loaded on startup. The folder you last exported into is kept there too, and whether the mouse is on.

---

## Window version (optional)

Phosphor is a terminal program, and the terminal version is the main one —
everything is made for it first, and it is what runs on a Raspberry Pi and
over SSH. For those who would rather not keep a terminal open, the same
screen can also open in a window of its own. It is not a different program:
the same screens, the same keys, the same sound. Nothing can only be done
in the window.

**Installing it.** The Windows download has it built in. On a Mac or
Linux, add it when you install:

```
cargo install phosphor-studio --locked --features gui
```

The Raspberry Pi download leaves it out entirely: on a Pi, the terminal
version is the one to use.

**Starting it.** `phosphor --gui`. Plain `phosphor` is the terminal version,
as always. A build without the window says so and tells you how to get it.

**What is different — only the window:**

- Sharp text at any size, and blocks, meters and the clips' dotted pictures
  drawn edge to edge with no gaps between the cells.
- Waveforms, clips' notes, the piano roll, meters, faders and knobs are drawn
  in full resolution, in the same places and answering the same keys and
  clicks: smooth waveforms, rounded notes shaded by velocity, crisp grid
  lines, a playhead that glides, meters with exact peak marks.
- The synths' and effects' pictures are drawn smooth too: envelopes and
  filter curves shaded with handles on them (the stage you are on lit, and
  a dot riding the newest note's envelope), oscillator waves as a smooth
  line with a synced wave's restarts marked, the DX7's algorithm as keys,
  the organ's drawbars as real sticks, EQ and compressor curves, and the
  boxes round the knobs as panels. The CS-80's keys are little keys and its
  ribbon a strip, the vocoder's bands slim lit bars, the pitch shifter's and
  the time processor's marks and the limiter's meter drawn fine, the
  parameter lists' bars slim sliders, and the DX7's tile in the chain shows
  its carriers' envelopes.
- **Motion** (the sparks, the glowing notes and the lit clips while a song
  plays) is on full in the window, drawn as soft light. The window keeps its
  own setting: Space+* there changes the window's and leaves the
  terminal's alone, so motion turned off in the terminal still leaves the
  window on full. On a Mac set to reduce motion (System Settings,
  Accessibility, Display) the window starts off until you choose otherwise
  with Space+*.
  Sparks there are small glowing embers with fading trails. The playhead
  is a lit rod with a white-hot core, a highlight running up it, and a
  flash where it meets each note it starts. The live lanes beside the
  roll (on a window 150 columns or wider) are a smooth road: notes come
  down it as lit bars, a beam of light rises up a lane while its note
  sounds and fades after, each note flares briefly as it lands, and the
  hit line pulses gently on the beat. On calm all of it is quieter, with
  no running highlight; nothing moves while the song is stopped.
- **The glow:** everything drawn glows softly, like a phosphor screen or
  neon — text, lines, knobs, meters — and the thing you are changing glows
  brightest: the knob or setting under the cursor (more while it is held),
  the notes or clip you are on, the playhead. The transport bar glows as a
  whole, its position a display of lit dots and its beat lights real lamps;
  while the song plays PLAY burns green, the position brightens and each
  beat's lamp flares, and while recording REC throbs red with the beat.
  Switches that are off stay dim. The background stays dark and the
  letters stay sharp. **Cmd+G** (Ctrl+Shift+G elsewhere) steps it
  full, soft, off; it is remembered. On a light theme (Paper, Manila,
  Contrast Light) the glow is a faint darkening round the ink instead, so the
  page stays clean. The terminal has no glow, so the key does nothing there.
- **Text size:** Cmd `=` / Cmd `-` / Cmd `0` on a Mac, Ctrl+Shift `=` / `-` /
  `0` elsewhere. It is remembered, and so is the window's size.
- **Right-click** always reaches Phosphor — no terminal setting needed.
- **On a Mac, Option is Alt** and Cmd+C / X / V / Z are Phosphor's copy,
  cut, paste and undo, with no terminal settings to change.
- **Drop a file** on the window to import it, as dropping it on a terminal
  does. **Paste text** with Cmd+Shift+V on a Mac, Ctrl+Shift+V or
  Shift+Insert elsewhere (Cmd+V and Ctrl+V stay Phosphor's own paste).
- **Closing the window** (or Cmd+Q / Cmd+W, or Quit in the Dock) is the
  same as quitting with `q`: if the song has unsaved changes you are asked
  first, in the window. Logging out, restarting or shutting down keeps the
  changes as a saved version (Space+U brings them back) and closes
  Phosphor; the system may say Phosphor held it up — do it again and it
  goes straight through.
- The title bar shows the song's name; on a Mac the close button's dot means
  unsaved changes, elsewhere a `*` before the name does. F11 (Ctrl+Cmd+F on
  a Mac) fills the screen.

The smallest window is 60 × 16 cells, the smallest screen Phosphor draws.
Like the terminal, the window rests while nothing on it moves.

**Its icon.** While the window is open, Phosphor's icon shows in the Dock
on a Mac, and in the taskbar, Alt+Tab and Explorer on Windows. On Linux it
shows on the window under X11. To start it from your desktop's menu (and
get the icon under Wayland too), copy two files from Phosphor's source:

```
mkdir -p ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
cp assets/linux/phosphor.desktop ~/.local/share/applications/
cp assets/icon/phosphor-256.png ~/.local/share/icons/hicolor/256x256/apps/phosphor.png
```

If your desktop can't find `phosphor`, change `Exec=` in the copied file to
its full path (often `~/.cargo/bin/phosphor`, written out in full).

**A Mac app to keep in the Dock.** Install Phosphor with the window first
(`--features gui`, above). Then, from a copy of Phosphor's source, run
`sh assets/macos/make-app.sh`. It makes `Phosphor.app` in your own
Applications folder (`~/Applications`), which opens the window version, so
you can find it in Spotlight and Launchpad and keep it in the Dock. It asks
before replacing one that is already there. The app starts your installed
Phosphor, so installing a newer one updates it too; if you move where cargo
installs programs, run the script again.

---

See also: [Getting started](getting-started.md) · [Playing live](live-performance.md) · [Troubleshooting](troubleshooting.md)
