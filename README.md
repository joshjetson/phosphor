<p align="center">
  <img src="assets/banner.svg" alt="Phosphor — a terminal-native DAW built in Rust" width="900"/>
</p>

<p align="center">
  <a href="https://github.com/joshjetson/phosphor/actions/workflows/ci.yml"><img src="https://github.com/joshjetson/phosphor/actions/workflows/ci.yml/badge.svg" alt="CI"/></a>
  <a href="https://crates.io/crates/phosphor-studio"><img src="https://img.shields.io/crates/v/phosphor-studio.svg?color=4fe3c0&label=crates.io" alt="crates.io"/></a>
  <a href="https://discord.gg/jqp2dR6FCN"><img src="https://img.shields.io/badge/Discord-join%20the%20community-5865F2?logo=discord&logoColor=white" alt="Join the Phosphor Discord"/></a>
</p>

<h3 align="center">A real DAW, in your terminal.</h3>

<p align="center">
  Phosphor is a complete DAW that runs where your code does: in a terminal window, over SSH, on a Raspberry Pi.<br/>
  Ten built-in synthesizers, a sampler, 19 drum kits and 1,659 patches — <strong>plus your own VST3 and CLAP plugins</strong>.<br/>
  Record audio, arrange a song, export it to WAV, MP3 or MIDI. All from the keyboard, with undo for everything.
</p>

```bash
cargo install phosphor-studio --locked && phosphor
```

<p align="center">
  <a href="https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-windows-x64.zip"><strong>⬇ Download for Windows</strong></a> &nbsp;·&nbsp; <a href="https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-linux-arm64.tar.gz"><strong>⬇ Download for Raspberry Pi</strong></a> &nbsp;·&nbsp; <a href="#quick-start">install guide</a><br/>
  <sub>Ready to run, nothing else to install · always the newest version · macOS and Linux: the one line above</sub>
</p>

<p align="center">
  <img src="assets/tracks.svg" alt="The Phosphor track view, animated" width="900"/><br/>
  <sub><em>an animated impression of the track view — see the real thing in the tutorial below</em></sub>
</p>

<p align="center">
  <a href="https://www.youtube.com/watch?v=repktjTQ18Y"><img src="https://img.youtube.com/vi/repktjTQ18Y/maxresdefault.jpg" alt="Phosphor tutorial video: the new look, device faces, the 8-band EQ, the sampler and VST3 plugins" width="680"/></a><br/>
  <strong>▶ <a href="https://www.youtube.com/watch?v=repktjTQ18Y">Watch the tutorial</a></strong> — the new look: device faces, the 8-band EQ, the sampler and VST3 plugins, by Binary Athletics
</p>

<h2 align="center">💬 <a href="https://discord.gg/jqp2dR6FCN">Join the Phosphor Discord</a></h2>

<p align="center">
  <strong>The home of the Phosphor community.</strong> Talk music and Phosphor, ask for new features,<br/>
  report bugs, and share the music you've made with it. Everyone's welcome.<br/>
  👉 <a href="https://discord.gg/jqp2dR6FCN"><strong>discord.gg/jqp2dR6FCN</strong></a>
</p>

---

## Why Phosphor

- 🖥️ **A terminal DAW that feels like a real DAW.** Tracks and clips on a
  timeline, a piano roll, a mixer with sends and effects, automation lanes
  for any knob,
  arranging, recording — the workflow you know from Ableton, Logic or FL
  Studio, drawn in text and driven entirely from the keyboard. As far as we
  know, nothing else in a terminal comes close.
- 🔌 **Your VST3 and CLAP plugins, in a terminal.** We believe Phosphor is
  the first terminal DAW — and the first DAW written in Rust — to host
  them. A plugin's controls become Phosphor knobs: turn them, learn them to
  a MIDI controller, wobble them with an LFO, save them with the song.
- 🎹 **Synths that aren't stock filler.** Faithful recreations, each built
  from the original's own data and measurements: a **DX7** with all 256
  factory voices, a **Prophet-6** with 1,000 programs across 10 banks, an
  **Oberheim TEO-5** with all 256, a **Jupiter-8**, a **Juno-60** with
  Roland's own patches, a **Juno-106** with all 128 of its factory patches,
  an **ARP Odyssey** with all three filter revisions, a **Little Phatty**, a
  physically modelled **Rhodes**, the **Phosphor Synth** with wavetables
  and wave sequencing, and a modern **Wavetable** synth whose tables you can
  draw, import and edit. 1,814 patches, built in.
- 🎛️ **A step sequencer that thinks in chords.** Any step can be a whole
  chord — major, minor, sevenths, quartal, or *diatonic* so it follows the
  scale — with its own voicing, and Euclidean rhythms spread hits with one
  knob. Put the chord device on a **sampler** and one key plays your sample
  as a full chord. We haven't seen another DAW do either.
- ⚡ **Rust, close to the metal.** A real-time audio thread with no locks and
  no allocation, mixing spread across every core, and the whole DAW in one
  11 MB binary that runs happily on a Raspberry Pi.
- 🎧 **What you hear is what you get.** Exports, freezes and bounces match
  playback exactly — mute, solo, chance and LFOs included — tested on every
  release. Undo for everything, automatic saved versions, crash recovery.
- 🍓 **Runs anywhere a terminal does — including a Raspberry Pi.** Plug a
  MIDI controller and an audio interface into a Pi and it becomes a
  standalone instrument. Put one in each room, wired to the speakers there,
  and reach any of them from your laptop over SSH: the sound comes out of
  the Pi in the room with you, with no cables to move. No MIDI keyboard?
  `Ctrl+K` turns your letters into one.

---

## What's new

**This week — 0.3.114 to 0.3.118.** Get it with
`cargo install phosphor-studio --locked`.

- ⌨️ **Play your computer keyboard.** `Ctrl+K` and the letters play the
  selected track, laid out like Ableton's and Logic's: `a s d f…` are the
  white keys, `w e t y u…` the black ones. Record with it, keep what you
  played, learn any keyboard layout with `r`. Chords and held notes in
  modern terminals. [More…](#play-your-computer-keyboard--ctrlk)
- ∿ **An LFO on any knob.** Point at a synth's cutoff, an effect's mix, a
  plugin's control, a fader or a pan, press `~`, and it moves in time with
  the song. [More…](#lfo--a-knob-that-moves-by-itself-)
- 🔗 **Linked clips.** `D` makes a linked copy; edit one and every copy
  changes. [More…](#linked-clips--one-clip-in-several-places-d-y)
- 🔁 **Looping clips.** `o` on a clip and its first bars repeat across its
  length — a 3-bar idea against 4-bar sections.
  [More…](#clip-loop--a-clip-that-repeats-its-start-o)
- 🎼 **A song key.** Pick D dorian and the tracks that follow the scale stay
  in it; the piano roll folds down to just the key's notes.
  [More…](#song-key--keep-every-note-in-the-scale)
- 🥁 **Euclidean rhythms.** One knob spreads hits evenly across a sequencer
  row — the patterns behind grooves all over the world.
  [More…](#euclidean-rhythms--spread-hits-evenly-with-one-knob)
- ⚡ **Snappier keys.** Fast playing and held keys are handled at once
  instead of one per screen redraw.

**Earlier this month — 0.3.100 to 0.3.113**, the biggest update Phosphor
has had:

- 🔌 **Your plugins, in Phosphor** — VST3 and CLAP, with plugin delay
  compensated and their full settings saved with the song.
  [More…](#plugins--clap-and-vst3)
- 🎙️ **Record real audio** — a voice, a guitar, any mic, with loop takes and
  latency corrected for you.
  [More…](#audio-tracks--record-a-voice-a-guitar-a-mic)
- 💾 **Export** to WAV, MP3 or MIDI, from the app or the command line.
  [More…](#export--the-song-as-a-file)
- 🎚️ **Tempo changes and time signatures**, ramps and 7/8 included.
  [More…](#tempo-changes-and-time-signatures--the-ruler)
- 🎹 **MIDI files** in and out.
  [More…](#midi-files--bring-a-song-in-send-one-out)
- 🔁 **Time-stretch** — loops follow the tempo and keep their pitch.
  [More…](#time-stretch--loops-follow-the-tempo)
- 🧱 **Arranging** — sections, track groups and freeze.
  [More…](#arranging--sections-groups-freeze)
- 🎼 **A chord track** every part can follow.
  [More…](#chord-track--chords-the-other-tracks-can-follow)
- ✋ **Keep what you just played** without having pressed record.
  [More…](#keep-what-you-just-played-spacek)
- 🛟 **Saved versions and undo history** you can see and step through.
  [More…](#saved-versions--spaceu)
- 🎲 **Chance** — notes that only sometimes play.
  [More…](#chance--notes-that-sometimes-play)

Tell us what you think, and what you're making, on
**[the Discord](https://discord.gg/jqp2dR6FCN)**.

---

## Index

**Get going** — [Video tutorial](https://www.youtube.com/watch?v=repktjTQ18Y) ·
[Overview](#overview) ·
[The main screen](#the-main-screen) ·
[Quick Start](#quick-start) ·
[Play your computer keyboard](#play-your-computer-keyboard--ctrlk) ·
[Copy and paste the usual way](#copy-and-paste-the-usual-way--ctrlc-ctrlv) ·
[Using the mouse](#using-the-mouse--click-what-youd-press) ·
[Make a beat with the mouse](#make-a-beat-with-the-mouse) ·
[Plugging in MIDI gear](#plugging-in-midi-gear) ·
[Hardware synths (MIDI out)](#playing-your-hardware-synths--midi-out) ·
[MIDI clock](#midi-clock--drum-machines-in-time) ·
[MIDI learn](#teaching-it-your-knobs-and-pads--midi-learn-m) ·
[No sound (WSL, servers)](#no-sound-or-nothing-moves-wsl-servers)

**Sounds** — [Instruments](#instruments) ·
[Adding a track](#adding-a-track--space-then-small-a) ·
[Presets and favourites](#presets-and-favourites--your-sounds-in-every-song-w--spacef) ·
[The library — search every sound](#the-library--search-every-sound-space-then-capital-l) ·
[Dream Synth](#dream-synth--your-sounds-split-across-the-keys) ·
[Plugins — CLAP and VST3](#plugins--clap-and-vst3) ·
[Sampler](#sampler--a-sound-on-every-key) ·
[Vintage Sampler 1](#vintage-sampler-1--the-12-bit-sampler-sound) ·
[Time Processor 1](#time-processor-1--chorus-flanger-doubler) ·
[Pitch Shifter 1](#pitch-shifter-1--move-a-track-or-the-whole-mix-up-or-down) ·
[Limiter](#limiter--make-a-track-or-the-whole-song-loud-without-going-over) ·
[Vocoder](#vocoder--plug-in-a-mic-and-make-the-synth-talk) ·
[Filter](#filter--sweep-it-wobble-it-let-the-kick-open-it) ·
[Saturator](#saturator--warmth-grit-and-fuzz-at-the-same-loudness) ·
[Gate](#gate--cut-the-spill-and-the-hum-or-key-a-snare-off-the-kick) ·
[Utility](#utility--gain-width-mono-bass-and-phase) ·
[LFO on any knob](#lfo--a-knob-that-moves-by-itself-) ·
[Automation lanes](#automation-lanes--knobs-moving-over-the-song-a) ·
[Device faces](#device-faces--see-the-sound-eight-knobs-at-a-time-v) ·
[Motion and the scope](#motion--the-screen-moves-with-the-music-space)

**Writing** — [Long clips in the piano roll](#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g) ·
[Euclidean rhythms](#euclidean-rhythms--spread-hits-evenly-with-one-knob) ·
[Chance](#chance--notes-that-sometimes-play) ·
[Velocity lane](#velocity-lane--how-hard-each-note-plays) ·
[Note tools](#note-tools--quantize-swing-groove-legato-strum-q--) ·
[Chord track](#chord-track--chords-the-other-tracks-can-follow) ·
[Chordulator](#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss) ·
[Tonnetz](#tonnetz--walk-from-chord-to-chord-one-key-a-move) ·
[Song key](#song-key--keep-every-note-in-the-scale) ·
[Count-in](#count-in--a-bar-of-click-before-you-record-spacec) ·
[Keep what you just played](#keep-what-you-just-played-spacek) ·
[Clip loop](#clip-loop--a-clip-that-repeats-its-start-o) ·
[Linked clips](#linked-clips--one-clip-in-several-places-d-y) ·
[Moving clips](#moving-clips-over-other-clips) ·
[Snap](#snap--clips-on-the-grid-or-free-) ·
[Right-click menu](#right-click-menu--what-you-can-do-here-) ·
[Cutting clips](#cutting-clips--the-razor-s-t) ·
[MIDI files](#midi-files--bring-a-song-in-send-one-out)

**Recording and arranging** — [Audio tracks](#audio-tracks--record-a-voice-a-guitar-a-mic) ·
[Sample from your browser](#sample-from-your-browser--record-what-the-computer-plays) ·
[Import a WAV or MP3](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i) ·
[Fades and crossfades](#fades-and-crossfades--smooth-edges-on-audio-clips-f) ·
[Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-) ·
[Tempo and time signatures](#tempo-changes-and-time-signatures--the-ruler) ·
[Time-stretch](#time-stretch--loops-follow-the-tempo) ·
[Arranging](#arranging--sections-groups-freeze)

**Finishing and keeping** — [Sends, returns and the master](#sends-returns-and-the-master) ·
[The mixer](#the-mixer--every-strip-side-by-side-space4) ·
[Export](#export--the-song-as-a-file) ·
[Saved versions](#saved-versions--spaceu) ·
[Undo history](#undo-history--spacez) ·
[Where files live](#where-files-live)

**Performing** — [The playground: launch loops, mix two decks](#the-playground--launch-loops-mix-two-decks-spacex)

**Practice and hardware** — [Fingers, the practice room](#fingers--the-practice-room) ·
[The Phosphor Deck](#the-phosphor-deck--an-optional-controller)

**Reference** — [Shortcuts, A to Z](#shortcuts-a-to-z) ·
[Controls](#controls) ·
[Themes](#themes) ·
[Features in detail](#features) ·
[Architecture](#architecture) ·
[Building from source](#building-from-source) ·
[Project structure](#project-structure) ·
[Configuration](#configuration) ·
[Contributing](#contributing) ·
[License](#license)

---

## Overview

Phosphor is a digital audio workstation that runs entirely in your terminal. It pairs a themeable TUI with a real-time audio engine, giving you a DAW you can use in a tiling window manager, on a Raspberry Pi, or anywhere a terminal lives.

**About SSH:** over SSH the screen comes to you, but the sound plays on the machine Phosphor runs on. That's what makes it useful for a Pi or studio computer wired to your speakers, controlled from a laptop in the same room. On a faraway server you'd hear nothing, though `phosphor --export` still renders songs there.

Each instrument track gets its own synthesizer instance with independent parameters. Every MIDI device you plug in is used at once, including ones plugged in while it runs. The audio engine runs on a dedicated real-time thread with lock-free communication — no mutexes in the audio path, ever.

---

## The main screen

**The transport, across the top.** On a terminal 24 rows or taller it
takes two rows:

- **Play state** — `▶ PLAY`, `■ STOP`, `● REC` or `● COUNT`. If your
  computer can't keep up with the audio, it says `⚠audio` in red instead.
- **Beat lights** — one for each beat of the bar. The first beat is lit in
  amber, and each light fades as its beat passes. A 6/8 shows two lights,
  because that's how it's counted.
- **The position** in big dotted digits: bar, beat, sixteenth. During a
  count-in it counts down in red.
- **The tempo, the signature, the key** and the switches: `● rec`, the
  loop, `click` and the count-in beside it (`cnt:1`). `Space+1` and `h`/`l`
  walk them. On a narrow screen they shorten (`lp:`, `clk`, `c1`) rather
  than disappear.
- **The clock**, and the **song strip** beside it: your whole song on one
  line. It shows how busy each part is, on its section's colour, with the
  loop in its band and the playhead.
- **The master meter** — left and right, and the loudest peak since you
  pressed play (`-3.2 pk`). It turns red at 0 dB. This is a peak level,
  not a loudness (LUFS) reading — the master's page has that (see
  [Sends, returns and the master](#sends-returns-and-the-master)).

On a short terminal everything fits on one row, and the song strip uses
whatever room is left.

**Tracks.** The headers get wider on wider terminals (12, 20 or 28
columns). The wider headers add the track's name, its instrument and
patch, a thin fader beside its dB, and a meter. The meter has a tick that
holds the last peak, the loudest peak in numbers, and a red clip light.
The peaks and clip lights reset each time you start playing. Every width
has the same cells, so `h`/`l` reaches the same things at any size. With
the fader held (`Enter` on it), `h`/`l` move it 1 dB and `H`/`L` move it
6 dB. A big move stops at 0 dB on the way past. The send buses (`snd a`,
`snd b`) and the master have the same fader: on a bus it sets how loud
the effect comes back into the mix, on the master how loud the whole
song is. They start at 0 dB.

**The ruler.** On a terminal 36 rows or taller, the song's sections get a
row of their own above the bar numbers. On a shorter one, their names sit
on the bar numbers instead. Each section has a line in its
colour showing where it ends.

**The piano roll.** The keys on the left light up while their notes play:
in the track's colour for the clip, brighter for the keys you're holding.
On a wide terminal (150 columns or more), a note panel on the right shows
the note under the cursor. It gives the note's name, where it starts, its
length and velocity, the chord it's part of, and whether it's in the
song's key. It also shows how the clip's velocities spread from soft to
hard. With columns highlighted, it adds them up instead.

**Live lanes.** Press play and the note panel comes alive: it turns into
a road of lanes, one per track, and the notes of the next bar come down
it toward the line at the bottom. Each note lands on the line the moment
it plays. A playing note glows orange (your theme's accent) and swells
for a moment as it lands. The track's name under the line lights up
with it, then fades.

- The open clip's track always has a lane. The other lanes go to the
  tracks playing nearby, up to five in all.
- Muted tracks, and tracks a solo leaves out, are drawn faded and never
  light up, so the panel shows what you hear.
- Playing your keyboard lights the lane of the track it plays, even
  while the song is stopped.
- Stop, and the panel is the note panel again. While playing, its bottom
  line still names the note under the cursor (`C4 3.1.1 1/8 v96`).
- It only shows things. It takes no keys and no clicks, and the piano
  roll works just the same.

**The Space menu.** `Space` opens every action at once, in five groups:
PLAY, SONG, EDIT, GO TO, SETUP. Each has its letter and a few words. A
letter runs it, `j`/`k` and `Enter` work too, and the bottom line says in
full what the highlighted item does. `Space` again plays or stops. `/`
searches every action and every key in help: type a word, `↑`/`↓` to pick,
and `Enter` runs the action or opens the help card for that key. `Esc`
clears the search, then closes the menu.

---

## Quick Start

### Windows: download and run (no setup)

1. **[Download Phosphor for Windows](https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-windows-x64.zip)** — always the newest version.
2. Right-click the downloaded zip → **Extract All…** → **Extract**.
3. Open the folder it made, right-click an empty space in it, and choose
   **Open in Terminal**. (That opens **Windows Terminal**, which Phosphor
   needs; on Windows 10, get it free from the Microsoft Store first.)
4. Type `.\phosphor.exe` and press Enter.

That's it: Phosphor uses your sound card directly, nothing else to
install. If Windows says *"Windows protected your PC"*, click **More info →
Run anyway** (the program is new, not unsafe). To update later, download
the same link again.

### Raspberry Pi 4 or 5: download and run

**[Download Phosphor for Raspberry Pi](https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-linux-arm64.tar.gz)** (64-bit Raspberry Pi OS,
bookworm or later), then:

```bash
tar -xzf phosphor-linux-arm64.tar.gz
cd phosphor-*-linux-arm64
sudo install -m 755 phosphor /usr/local/bin/phosphor
phosphor
```

### macOS, Linux, or building it yourself

Everything else is one command, `cargo install phosphor-studio --locked`,
which needs the Rust toolchain; each platform has one thing to do first.
Start with yours:

**Windows** — you don't need this section: use the
[download above](#windows-download-and-run-no-setup), which is ready to
run. Building from source is only for people who want to change the code
(it needs Rust from [rustup.rs](https://rustup.rs) plus the Visual Studio
C++ Build Tools, which its installer offers to set up). Your files land
in `%APPDATA%\phosphor`.

**macOS** — if you have never compiled anything on this machine, run
`xcode-select --install` once and let it finish. Then install Rust from
[rustup.rs](https://rustup.rs). Your files land in `~/.phosphor`.

**Linux** — install Rust from [rustup.rs](https://rustup.rs), plus the
ALSA headers the audio layer compiles against — without them the install
command fails halfway with a wall of C errors. Debian/Ubuntu:
`sudo apt install build-essential pkg-config libasound2-dev`. Fedora:
`sudo dnf install alsa-lib-devel`. Arch: `sudo pacman -S alsa-lib`.
Your files land in `~/.phosphor`.

**Raspberry Pi 4 or 5** (or any other 64-bit ARM Linux) — no Rust
needed: use the [download above](#raspberry-pi-4-or-5-download-and-run).
`phosphor --benchmark` tells you whether the board keeps up.

Then, on every platform, the same command — and after it finishes, the
program is simply `phosphor` in your terminal:

```bash
# Install from crates.io — the --locked flag is required. It builds with
# the exact dependency versions the release was tested with; without it
# cargo picks newer ones, which now demand a newer Rust than the crate's,
# and the build fails.
cargo install phosphor-studio --locked

# Then run it
phosphor

# Or clone and build — this is how to get the newest version, which may
# be ahead of the one published on crates.io
git clone https://github.com/joshjetson/phosphor.git
cd phosphor
cargo install --path . --locked

# Run (TUI is the default)
cargo run --release

# Run with debug logging (PowerShell on Windows:
#   $env:PHOSPHOR_DEBUG=1; cargo run --release)
PHOSPHOR_DEBUG=1 cargo run --release

# Run without audio (UI development)
cargo run --release -- --no-audio

# Run without MIDI
cargo run --release -- --no-midi
```

**First steps once running** (or watch the [video tutorial](https://www.youtube.com/watch?v=repktjTQ18Y) to see
it all in action):

1. Press `Space` to open the command menu
2. Press `a` to add an instrument track
3. Select an instrument and press `Enter`
4. Play your MIDI controller — sound comes out. No MIDI keyboard? Press
   `Ctrl+K` and play the letters instead
5. Use `j/k` to navigate synth parameters, `h/l` to adjust values — the
   first one is the patch selector
6. Press `Tab` to reach `[inst]`, the instrument's full panel, laid out in
   columns with room for all of it; `Tab` again for the piano roll
7. Press `Space` then `v` to change the color theme

### Plugging in MIDI gear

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

### Playing your hardware synths — MIDI out

A track can play a synth or drum machine over MIDI instead of a sound of
its own: its clips, the keys you play, its arp and chord devices and its
controller lanes (mod wheel, bend, aftertouch, CCs) all go out of a MIDI
port, on the track's channel.

1. `Space` then small `a`, the **Tracks** family, **External synth (MIDI
   out)**, `Enter`.
2. Its `[inst]` tab shows `EXTERNAL`: `Enter` on **port** lists your MIDI
   outputs — pick the synth's. The track takes its name.
3. `j`/`k` to **channel**, **bank** and **program**, `h`/`l` to set them
   (`H`/`L` by more). The program goes out when you pick it, when the song
   opens and when the synth is plugged in — never when you press play, so
   an edit you made on the synth is safe.
4. **latency** is how late the synth sounds. Phosphor sends its notes that
   much early and holds the rest of the mix back to match, so it lands on
   the beat with everything else.

**Fader and pan.** On an external synth's row the fader is the synth's
MIDI volume (CC 7) and the pan its MIDI pan (CC 10): the fader cell reads
the CC 7 value (`127` at the top), and moving either, or a lane or LFO on
it, sends the new value. Opening the song or pressing play sends nothing,
so the volume you set on the synth stays until you move them. Sends, the
channel EQ and audio effects need audio, so they are dimmed, say so, and
an audio effect can't be added; MIDI effects (arp, chords) work as ever.

To hear the synth through Phosphor, plug its audio into input 1/2 and
record it on an audio track. Stop, mute, a loop going round, a port or
channel change and deleting the track end every note it sent, so nothing
hangs; `Space+!` also sends all notes off on every channel. The port is
saved by name: open the song with the synth unplugged and its `ext` tag
shows red, and it plays again the moment you plug it in (first freeing any
note the synth was left holding). Two interfaces of the same model show as
`Name` and `Name (2)`. An audio export
or a freeze can't include a synth in the room — record it to audio first;
a MIDI file export has its notes. Everything you change undoes with `u`.

### MIDI clock — drum machines in time

`Space+G`, then `Tab` for the **MIDI** tab, lists your MIDI outputs. `j`/`k`
to one and `Enter` to choose when it gets the clock: **off**, **while
playing**, or **always** (also while stopped, so a synth's tempo-synced
LFO and delay keep time). `h`/`l` move its offset by 0.1 ms (`H`/`L` by
1 ms) for a box that follows a little late. Playing from bar 1 sends Start;
from anywhere else, the song position and Continue. The clock follows tempo
changes, and each time a loop goes round or you jump while playing it tells
the drum machine where the song went (Stop, the position, Continue), so a
three-bar loop or one from bar 5 keeps the machine on the right bar. These
settings are kept for this computer, not in the song.

### Pressing a key harder — poly aftertouch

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

### Play your computer keyboard — `Ctrl+K`

No MIDI keyboard to hand? Press `Ctrl+K` from anywhere and the letters play
the selected instrument track, the same way a MIDI keyboard would. The
bottom bar says `-- KEYS --`.

```
 w e   t y u   o p        the black keys
a s d f g h j k l ; '     the white keys, a is middle C (C4)
```

- `z` / `x` move an octave down / up, `c` / `v` step the velocity
  (1, 20, 40, 60, 80, 100, 127 — it starts at 100).
- Record, keep (`Space+K`) and step-record work just as with a MIDI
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

### Copy and paste the usual way — `Ctrl+C`, `Ctrl+V`

Not a vim person? The keys every other program uses work too, alongside
Phosphor's own. **Ctrl works in every terminal — on a Mac too — so use
Ctrl:**

| Key | Does what | Same as |
|-----|-----------|---------|
| `Ctrl+C` | Copy | `y` |
| `Ctrl+X` | Cut — copy, then delete | `y`, then that spot's delete |
| `Ctrl+V` | Paste | `p` |
| `Ctrl+Z` | Undo | `u` |
| `Ctrl+Y` | Redo | `Ctrl+R` |

They work wherever the letter does — a clip in the lanes, highlighted notes
in the piano roll, a step, a MIDI effect or an LFO in the rack, a sampler
pad, a circle in the playground, the loop brace, points on the ruler — and
do exactly what the letter does there. A cut asks where a delete asks (a
clip, an effect), and `Ctrl+Z` puts it back.

`Ctrl+C` with nothing to copy asks `Quit Phosphor?  y/n`, and `Ctrl+C` at
that question quits. After a copy, the next `Ctrl+C` asks to quit, so
pressing it a few times always gets you out. In a name or a search,
`Ctrl+C` closes the field, as `Esc` does; the other shortcuts leave your
typing alone.

For redo, use `Ctrl+Y`: most terminals send `Ctrl+Shift+Z` as the same key
as `Ctrl+Z`, so there it undoes.

**Cmd on a Mac — optional.** `Cmd+C` and the rest belong to the terminal
app: they copy the text on the screen, not your song, and Terminal.app
can't pass `Cmd` to a program at all. If your hands want `Cmd` anyway,
iTerm2 can send Phosphor the code for each one. Make a profile just for
Phosphor (Settings → Profiles → `+`, name it `Phosphor`), then in its Keys
→ Key Mappings press `+` for each key, choose **Send Escape Sequence**, and
type:

| Shortcut | Esc + |
|----------|-------|
| `⌘C` | `[99;9u` |
| `⌘X` | `[120;9u` |
| `⌘V` | `[118;9u` |
| `⌘Z` | `[122;9u` |
| `⌘⇧Z` | `[122;10u` |

Open Phosphor in that profile. The trade-offs, and why it is a profile of
its own: in it, `⌘C` no longer copies screen text and `⌘V` no longer pastes
text (use the Edit menu for those), and other programs run there get codes
they may not understand. kitty, Ghostty and WezTerm can send the same codes
from their own key settings (`\x1b[99;9u` and so on).

On Windows Terminal, `Ctrl+V` pastes the clipboard's text by default; to
paste in Phosphor, remove that binding in its Settings → Actions.

### Using the mouse — click what you'd press

Phosphor is played from the keys, but you can click too. A click never
does anything new: it does what the key for that thing does, so everything
still undoes the same way.

Keys and mouse always work together, with no setting to switch: click
anything to jump there, then carry on with `h`/`j`/`k`/`l` or the arrows.

- **Click** `menu` at the top left for the Space menu, and `undo` and
  `redo` (`u` and `Ctrl+R`) under it — beside it on a short screen. They
  show from 100 columns; narrower, they are in the menu's undo history.
- **Click** `+ add` over the track names to add a track, as `Space` `a`.
- **Click** a pane, a track, a clip or a clip-view tab and the cursor goes
  there — a track is selected the way `Enter` selects it.
- **Click** `m` `s` or the arm dot on a track to mute, solo or arm it.
- **Click** a transport switch (rec, loop, click, count, take) to press it,
  or `PLAY` / `STOP` to start and stop.
- **Click a hint** on the bottom bar — `enter·open`, `esc·back` — and its
  key is pressed. A good way to learn the keys.
- **Click** a row of the Space menu or a help topic to run it; click
  outside the menu to close it.
- **Double-click** is `Enter`: a clip opens in the piano roll, a fader or
  the tempo holds for `h`/`l`. On an empty stretch of a track's lane it
  makes a new four-bar clip there (shorter if the next clip comes
  sooner), ready for notes.
- **Click** off the what's-new card to close it, or its `esc`.
- **Wheel** moves through the tracks, the piano roll's notes, or a list.
  `Shift` + wheel moves along the song.
- **Drag** a knob or a fader to turn it — see below.
- Rest the pointer on something and it is underlined, and the bottom bar
  says what a click does and which key does the same. Any key puts the
  hints back.

**Knobs and faders.** Click a knob to pick it, then drag up or right to
turn it up and down or left to turn it down — one `h`/`l` step a row or a
column, and the knob stays in your hand wherever the pointer wanders. So
a knob drags up and down, a fader drawn along its row (a panel's, the
`[synth]` column's, a track's fader, pan and sends) drags sideways, and
both work on either: whichever way you start is the way it turns, so a
hand drifting off the line changes nothing. Switches and pickers step
through their choices as you drag. A whole drag is one `u`.
The wheel turns a knob too, but only the one you have already picked, so
scrolling past a panel never moves anything. Clicking, dragging and the
wheel work on every instrument panel and face, the `[synth]` column, every
effect, a plugin's controls, the MIDI effects, the Chordulator, the LFO
box, the sampler's pad knobs, the step grid's step and pattern knobs and
a track's fader, pan and sends. Double-click a knob on
an instrument's panel or face, or an effect's, to type a value (on a
sampled loop's `bpm` it holds the knob so you can type the tempo).

**The EQ.** Click a band's number on the curve (or its chip under it) to
pick it, drag across to move its frequency and up or down for its gain
(a low or high cut has no gain, so up and down is its Q). The wheel on
the picked band turns its Q. Double-click a band to hold it: its type,
frequency, gain, Q, slope and on switch come up under the chips, and each
clicks, drags and double-clicks like any other knob.

**Lists and buttons.** Click any row of a list — the effect rack, the
add-instrument browser, presets, the file picker, saved versions, the undo
history, plugins, the practice drills — to move there; double-click to
choose it, the same as `Enter`. In `[trk fx]`, click a slot's dot to
bypass it and drag a slot up or down to move it along the chain. Click a
page name or dot on a face to turn to it, or a device along the top to
open it. A question's `y yes` and `n no` are buttons too.

**Cutting clips.** Click the `✂` left of the bar numbers for the razor:
a dotted line follows the pointer over a clip, and a click cuts there.
Click the `✂` again (or `Esc`) when done — see
[Cutting clips](#cutting-clips--the-razor-s-t).

**Clicking out of a mode.** A click outside the ruler, the loop brace,
the razor's lanes or edit mode closes it the way `Esc` would, keeping your work, and then does
its job. A click away from a control search (`/`) closes it the way
`Enter` would, keeping the control it found. A knob, fader or clip held with `Enter` is
let go, its value kept. In edit mode, a click on a note moves the note
cursor there. The computer keyboard (`Ctrl+K`) stays on while you click:
clicks act, and the letters go on playing.

**Editing with the mouse.** The editors take drags, and each drag is one
step of undo. Press `Esc` while still holding the button to call a drag
off: everything it did is put back, as if it never happened. Any other key
ends the drag and keeps it.

- **Piano roll.** Click an empty cell to draw a note there (as `n`), and
  keep dragging to set its length. Click a note to select it and drag its
  middle to move it along the grid and up or down. Drag its end — the last
  quarter of the note, up to three cells — to make it longer or shorter,
  or its first cell to move its start (on a note five cells wide or more).
  The handle lights up when the pointer rests on it. A note only a cell or
  two wide is stretched from the empty cell just after it (a click there
  still draws a new note), or zoom in (`z`). Selected notes travel as a
  set: notes you pass over on the way stay where they are, with the mouse
  or the keys. The edge lands on the nearest grid line; press `#` in the roll to
  turn the snap off and it lands right where you drop it. With several
  notes selected, they all change together. `Ctrl`-drag on empty space selects a box of notes (`Shift`-drag too,
  where the terminal lets it through); drag one of them
  to move them all. Right-click a note to delete it (as `d`), or right-drag
  across several. Click the note names on the left to hear them.
- **The lane under the notes** (`A`). Click a column to set it — the top
  row is loudest — and drag across to draw a line through every column
  you cross. In the velocity lane, only highlighted notes change while
  some are highlighted.
- **Step grid.** Click a step to write or clear it (as `n`); drag along the
  row to paint the rest the same way. Right-click clears (as `x`). Click a
  lane's name to pick it.
- **Clips.** Press anywhere on a clip and drag to move it: an outline
  follows the pointer, past any other clip, and it lands where you let go,
  covering what is there (see
  [Moving clips](#moving-clips-over-other-clips)). The first and last cell
  of its bottom row are handles: drag the last to stretch it, the first to
  trim its front, as `H`/`L` and `Ctrl`+`h`/`l` do (they light up when the
  pointer rests on them; a clip narrower than four cells just moves). A
  frozen track asks first. Hold `Ctrl` (or `Alt`) while you drag a clip to
  copy it: the copy lands where you let go, as a paste does (on a Mac use
  `Ctrl`, since Option is kept for selecting text). `Ctrl`+click without
  moving adds a clip to the selection — on a Mac that is the right-click,
  so there `Shift`+click or `Option`+click adds it, whichever your
  terminal passes through (many keep one of them for selecting text); the
  box drag and `H`/`L`/`J`/`K` always work. A drag on an empty stretch
  of lane draws a box that selects every clip it meets. A dragged edge near
  another clip, the playhead or the loop brace snaps onto it (see
  [Snap](#snap--clips-on-the-grid-or-free-)).
- **Right-click** a clip, a lane, a track's name or the bar numbers for a
  menu of what you can do there, each item with its key (on a Mac,
  `Ctrl`+click too, if your terminal passes it through; see
  [Right-click menu](#right-click-menu--what-you-can-do-here-)).
- **Clips onto another track.** Drag a clip up or down onto another
  track: an outline shows the track and the beat it will land on, and the
  bottom bar says where. Let go and it moves there, and plays from there
  at once; one `u` puts it back. With `Ctrl` held it is a copy instead. A
  track that cannot take it turns the outline red and the bar says why (a
  recording on an instrument track, notes on an audio track, a bus, or a
  linked copy in the way); let go there and nothing changes. Hold the clip above or below
  the tracks to scroll more into view. `Esc` before you let go calls it
  off. A linked clip stays linked wherever it goes.
- **Sampler.** In the trim strip (`t`), drag the `[` or `]` marker to move
  the start or end; press anywhere else on the waveform and the nearer
  marker jumps there. You hear the region when you let go. On the chop
  screen, drag a cut to move it, or click between cuts to pick and hear
  that slice.
- **Over the lanes.** Click a section's name to jump to it, as `'` and its
  number do. Drag the loop brace's ends, or its middle to slide it.
- **Keyboards.** Click a pad on the sampler's keyboard to pick and play it,
  or a key of the chordulator's keyboard to play it.

**Selecting text.** While Phosphor reads the mouse, your terminal wants a
key held to select text: `Shift` in most (kitty, WezTerm, Alacritty, GNOME
Terminal, Konsole, Windows Terminal), `Option` in iTerm2, `fn` in macOS
Terminal. In tmux, clicks reach Phosphor with `set -g mouse on`. In
iTerm2, dragging needs *Settings › Profiles › Terminal › Enable mouse
reporting* ticked (it is by default).

**Turning it off.** `Space` then capital `M` turns the mouse off, and on
again; Phosphor remembers. `phosphor --no-mouse` leaves it off for one run.

### Make a beat with the mouse

Every step below is a click. Only naming the song needs the keyboard.

1. **Close the card.** On a first run, click anywhere off the what's-new
   card.
2. **Add drums.** Click `+ add` over the track names. Click **Tracks**,
   then double-click **Step sequencer**. It plays the 808 kit; drag the
   `kit` knob on the left to try another kit.
3. **Write the beat.** Click the squares of the grid: `BD` is the kick,
   `SD` the snare, `CH` the hats. Drag along a row to fill it. Right-click
   clears a step.
4. **Play it.** Click `STOP` / `PLAY` at the top (or `play:off` on a small
   screen). Click it again to stop.
5. **Add a bass.** Click `+ add`, click **Synths**, and double-click a
   synth. To pick its sound first, click the synth once, then double-click
   a patch on the right.
6. **Write the bassline.** Click a square in the piano roll to draw a
   note; the first one makes the clip. Drag to make a note longer. Or
   double-click an empty part of the track's lane to make a clip at that
   bar first.
7. **Loop it.** Click `loop` at the top, then `enter·on` on the bottom bar.
   Drag the brace's ends on the bar numbers.
8. **Record.** The new track is armed (the dot by its name). Click `rec`,
   then `PLAY`, and play your MIDI keyboard — or click the note names down
   the piano roll's left side. Click `STOP`, then `rec` to switch recording
   off. On a small screen `rec` and `loop` are in the menu.
9. **Tempo.** Drag `bpm` up or down.
10. **Mix.** Click `m` or `s` on a track to mute or solo it, and drag its
    fader.
11. **Undo.** Click `undo` at the top left (or `redo`). On a screen under
    100 columns: `menu`, then **history**, then `u` on the bottom bar.
12. **Save.** Click `menu`, then **save**, type a name, and click `enter`.
    To make an audio file, click `menu`, then **export**, then `enter`.

### Teaching it your knobs and pads — MIDI learn (`M`)

Any controller works, not only the Phosphor Deck: an Akai MPK mini, an
Arturia MiniLab, a Novation Launchkey, the cheap no-name box from the bottom
of the drawer. Tell Phosphor what each knob does:

1. Point at a control — a row on the instrument panel, a track's `vol`, `pan`
   or `snd`, or `rec` / `loop` / `met` on the transport pane.
2. Press `M`. The bottom bar says *move a knob or press a pad on your
   controller…*
3. Move a knob (or press a pad). The bar says what it learned, for example
   `CC 74 on MiniLab → Prophet-6 cutoff`. `Esc` instead calls it off.

`Space` `c` opens the **midi map**: everything that can be learned and what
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

### Staying up to date

The first time you run a version you have not seen, phosphor shows a
**what's new** card — a short note on what changed, scrollable with `j`/`k`,
closed with `Esc` or `Enter`. It reads the same summaries kept in
[`CHANGELOG.md`](CHANGELOG.md).

Phosphor also checks crates.io in the background — at most once every six
hours, and silently if you are offline — and if a newer version is published
it shows a single line in the bottom bar telling you the one command that
updates it: `cargo install phosphor-studio --locked`. Press `Esc` at the track
list to dismiss it. To turn the check off entirely, set
`PHOSPHOR_NO_UPDATE_CHECK=1` in your environment.

### Will my computer keep up? — `phosphor --benchmark`

Run `phosphor --benchmark` on any computer — a laptop, a Raspberry Pi —
before you rely on it for music. It plays a busy song (every instrument,
effects, sends and a loop recording) through Phosphor's real sound engine
for about half a minute, first on one core and then on all of them, and
times every block of sound against the time it has. Then it says, in a
sentence, whether that computer has plenty of room, keeps up, or will
break up on a song that heavy. Close other busy programs first: anything
else using the processor makes the result look worse than it is.

### No sound, or nothing moves (WSL, servers)

With no sound card to play through, Phosphor keeps time on its own: the
playhead, the step sequencer and recording all move as usual, you just
hear nothing. The bottom bar says `no sound` once and the top bar shows
**⚠SILENT** in red for as long as it lasts. The meters still move — they
show what would be playing. Exporting is unaffected: it never used the
sound card. If a working device stops answering partway through, the same
thing happens, and when it comes back the sound does too.

**WSL on Windows.** WSL 2 with WSLg (Windows 11, or `wsl --update` on
Windows 10) carries sound to Windows through PulseAudio — WSLg sets
`PULSE_SERVER` for you — but Phosphor speaks ALSA, which needs a bridge
to it:

```bash
sudo apt install libasound2-plugins pulseaudio-utils alsa-utils
printf 'pcm.!default { type pulse }\nctl.!default { type pulse }\n' >> ~/.asoundrc
```

The `>>` adds the two lines to the end of `~/.asoundrc`, making it if
there is none, so nothing you already have there is lost.

Then check: `speaker-test -c2 -t sine` should play a tone (Ctrl+C stops
it), and `pactl info` should name a server. If `pactl info` fails, WSLg is
not running — update WSL and restart it with `wsl --shutdown`. Once the
tone plays, start Phosphor again.

`--no-audio` keeps time the same way, without the warning.

---

## Instruments

### Synthesizers

| Instrument | Type | Voices | Patches | Description |
|-----------|------|--------|---------|-------------|
| **Phosphor Synth** | Wavetable / vector | 8 | **229** | Four oscillators with vector mixing, 16 wavetables, per-oscillator wave sequencing, Moog-style ladder, 6-slot mod matrix, keymapped drum patches |
| **Wavetable** | Wavetable | 8 (up to 16) | **100** | Two oscillators on 49 tables of our own, every warp, unison with spread, sub and noise, two filters in series or side by side, three envelopes, four LFOs you can draw, four macros, a 32-slot mod matrix you route by picking up a source; import your own tables, edit them frame by frame |
| **DX7** | FM | 16 | **1,024** | All 8 original factory cartridges (`ROM1A`–`ROM4B`, 256 voices) plus 24 themed banks (768 more voices across electric pianos, basses, brass, strings, pads, leads, organs, bells, mallets, plucks, percussion, orchestra, textures and electro) |
| **Jupiter-8** | Analog poly | 8 | **64** | All 64 factory patch names, full 32-control panel, two envelopes |
| **ARP Odyssey** | Duophonic | 2 | 44 | Complete 59-control front panel, all three filter revisions (4023/4035/4075), ADSR *and* AR envelopes, sample and hold |
| **Rhodes** | Physical model | 16 | 26 | Tine and tonebar as a coupled fork, inharmonic cantilever modes, nonlinear magnetic pickup |
| **B3 Organ** | Tonewheel organ | all keys | 28 | 91 tonewheels on the instrument's own gear ratios, two manuals and pedals with nine drawbars a set, key click, single-trigger percussion, the scanner vibrato and chorus, expression and drive, and a Leslie with a spinning horn and drum |
| **Juno-60** | DCO poly | 6 | **56** | All 56 factory patches, read off Roland's patch charts; complete 25-control front panel measured against the hardware |
| **Juno-106** | DCO poly | 6 | **640** | All 128 factory patches in the instrument's own bytes plus 512 more in 12 banks by sound (bass, lead, pad, strings, brass, keys, organ, pluck, bells, synth, arp/seq, perc/fx); every envelope, LFO and filter move worked out the way its CPU does, 236 times a second; the bass-boosting high-pass; POLY 1, POLY 2, unison and portamento |
| **Little Phatty** | Mono Moog | 1 | **100** | Continuously morphing oscillators (triangle→saw→square→pulse, band-limited at every position in between), hard sync, 1/2/3/4-pole ladder, pre- and post-filter overload, the one-bus mod matrix with its spare destination, glide, and the three keyboard priorities |
| **Prophet-6** | Analog poly | 6 | **1,000** | 500 factory programs plus 500 more in 5 themed banks (`leads & bass`, `motion pads`, `bass & pluck`, `brass & pads`, `motion & fx`). Morphing oscillators with a triangle sub, resonant high-pass *and* SSM2040-lineage low-pass in series, poly mod (filter envelope and oscillator 2 into oscillator 1's frequency, shape and width and into both filters, at audio rate), per-oscillator slop, unison with chord memory, aftertouch, analog distortion |
| **CS-80** | Analog poly | 8 × 2 | **742** | Two complete synthesizers on every key, each with a high-pass and a low-pass filter and the IL-AL filter envelope; key-by-key after touch, the ribbon, the sub oscillator, the ring modulator and the chorus/tremolo; the owner's manual's 22 factory voicings read from its chart, 16 of Phosphor's own, and 715 more in 18 banks by sound (brass, strings, pads, leads, basses, keys, plucks, percussion, sequences, effects) |
| **TEO-5** | Analog poly | 5 | **256** | All 256 factory programs, decoded from Oberheim's own SysEx. The SEM state-variable filter, whose state control morphs continuously from low pass through notch to high pass with band pass on a switch; through-zero FM between the oscillators; three independently mixable waveshapes each, hard sync, a square sub and white or pink noise; two OB-8-curve DADSR envelopes; a global LFO and a per-voice one; a 16-slot modulation matrix of 20 sources against 65 destinations; twelve effect algorithms; unison with stored chord memory |

### The Juno-106

The Juno-106 sounds like a Juno-60 with a computer inside, because it is
one: a chip works out every envelope, LFO and filter move 236 times a
second. That gives it its snappy, slightly clicky attack and its stepped
sweeps. Add one from `Space a`, under **analog poly**.

- **HPF 0 is a bass boost**, not "off". Most factory patches use it. Set
  `hpf` to `1` for a flat sound.
- **Unison** is a hidden button combination on the real one. Here it is the
  third position of `assign`: all six voices on one note, and louder.
- **Portamento**: turn `porta` on and set `porta tm` for the glide speed.
- **Your keyboard's wheels** play the bender: the pitch wheel bends by
  `bend dco` (a whole tone to start with) and moves the filter by
  `bend vcf`; the mod wheel brings in vibrato at the `lfo mod` depth.
- **Changing patch keeps** `assign`, the portamento and the bender
  settings, as the real one does.
- **640 patches in 28 banks.** After the 128 factory patches (banks `A1`–`B8`)
  come 512 more in 12 banks by sound: `bass`, `lead`, `pad`, `strings`,
  `brass`, `keys`, `organ`, `pluck`, `bells`, `synth`, `arp/seq` and
  `perc/fx`. On the patch, `h`/`l` (or the left/right arrows) step inside
  the bank; `k` (or the up arrow) goes up to the bank row, where `h`/`l`
  or the arrows change bank on the same place, and so do `H`/`L`
  (`Shift`+left/right) on the patch.
- A few factory patches were made to be played a certain way — in unison,
  an octave up or down. The panel tells you; it never changes your
  settings for you.

### The B3 organ

A Hammond B-3 with its Leslie speaker. Add one from `Space a` (type
`organ`, or find it under **fm · keys**). Every key you play sounds; the
organ costs the same however many keys are down.

- **Drawbars** make the sound. Open the `[inst]` tab and press `]`: each
  page is a set of nine bars, 16' on the left to 1' on the right, hanging
  down like the real ones. `h`/`l` picks a bar, `j` pulls it out (louder),
  `k` pushes it in. Type nine digits to set a whole set the way organists
  write it: `888000000` is the classic jazz sound. You can click or drag a
  bar with the mouse too.
- **Two sets per manual**: the B set and the A# set. Set up two sounds and
  flip between them with `up set` on the SWITCHES page. `y` copies a set,
  `p` pastes it onto another.
- **The Leslie**: press `t` to switch between slow and fast, and listen to
  it speed up. `T` stops it. Your mod wheel does the same: push it past
  halfway for fast, pull it back for slow. Set `sus ped` to `leslie` if you
  want your sustain pedal to switch it instead.
- **Percussion** (`perc`) adds the plucked attack to the upper manual, on
  its B set. While it is on, the 1' bar is silent, as on the real organ.
- **Vibrato and chorus**: `vibrato` picks V1-V3 or C1-C3; `vib up` and
  `vib lo` choose which manual has it.
- **More than one keyboard?** `keys` set to `channels` plays the upper
  manual on MIDI channel 1, the lower on 2 and the pedals on 3. `split`
  splits one keyboard into pedals, lower and upper at the `split` and
  `ped spl` notes.
- **An expression pedal** on controller 11 swells the organ. Changing
  program keeps the Leslie's speed, the expression and how the keys are
  set up.

### The CS-80

The Yamaha CS-80 plays two synthesizers on every key, channel I and
channel II, and you play it with your hands as much as your fingers. Add
one from `Space a`, under **analog poly**.

- **Two synths per key.** `mix` balances channel I against channel II.
  Each channel has its own pages, `I VCO` to `I TOUCH` and the same for
  `II`. Press `o` to jump to the same control on the other channel, `y`
  to copy a whole channel and `p` to paste it onto the other one.
- **The ribbon bends from where you touch it.** On the face, drag along
  the ribbon above the keys: left bends down, right bends up, and letting
  go springs straight back. With `bend` on `RIBBON`, your pitch wheel bends
  the same way: about an octave up, much further down.
- **Press harder after the strike.** Each key has its own after touch:
  `aft br` brightens and `aft lv` swells that one note. A keyboard that
  sends key pressure plays it note by note; one that sends channel
  pressure presses every held note. With the mouse, hold a key on the face
  and drag up. The computer keyboard cannot send pressure.
- **How hard you strike** sets `init br` (brightness) and `init lv`
  (level), and `init bnd` starts a hard note flat and slides it up.
- **The patches**: bank A is the 22 factory sounds as the owner's manual
  pairs them (brass, strings, organ and more), read from its slider chart.
  Bank B is sixteen of Phosphor's own. Changing patch keeps your tune,
  volume, bend lever and drift.
- **742 patches in 20 banks.** After A and B come 715 more, in banks named
  for the sound: `charts` (more patches from panel charts), `brass`,
  `strings`, `pad 1`–`3`, `lead 1`–`3`, `bass 1`–`2`, `keys 1`–`2`,
  `pluck`, `perc`, `seq` and `fx 1`–`2`. On the patch, `h`/`l` step
  through the bank you are in. Press `k` to go up to the bank row
  (**bank brass of 20**): `h`/`l` there change the bank, and `j` comes
  back down. `H`/`L` on the patch change the bank too. The patch shows
  its place and a short name (`07 RichBrass`); the full name shows when
  you change bank and in the add list (`Space a`). Each bank starts with
  its easiest sounds and ends with its strangest. They are all level-matched, so stepping through is
  a fair listen. A song saved on any of them opens on it again.
- **Sustain** rings released notes on: mode `I` lets each one fade on its
  own; mode `II` rings the last ones until your next note cuts them.
- Eight voices. A ninth note takes the oldest (the original ignores it).

The Juno-60 now answers your keyboard's wheels too: the pitch wheel bends a
whole tone and the mod wheel adds vibrato. On both Junos the wheel's vibrato
comes in at once, even while the LFO delay is holding the panel's vibrato
back, and a filter turned up until it sings now sings in tune.

### The Wavetable

A wavetable is a row of waves. Each of the Wavetable's two oscillators
reads one, and `pos` moves along the row, so turning it — or letting an LFO
or an envelope turn it — morphs the sound from one wave to the next. Add
one from `Space a`, under **phosphor**. The picture above the knobs shows
the row with the wave you are hearing lit.

- **Pick a table**: `table` steps through 49 of them — basic shapes, analog
  filter sweeps, sync, phase distortion, FM, vowels, bells, breath, noise —
  all made by Phosphor's own formulas.
- **The patches**: a hundred, in ten banks — init, bass, lead, pad, pluck,
  keys, chord, seq, fx, texture. They all stand at about the same
  loudness, so stepping through is a fair listen. In every one the mod
  wheel does something and velocity reaches the level.
- **Move a knob with something else (modulation)**: on any knob press `a`,
  pick a source (an envelope, an LFO, a macro, velocity, the wheel…) with
  `j`/`k`, `Enter`, then `h`/`l` sets how far it moves the knob and `Enter`
  keeps it. Or go to the top of the panel, `k` onto the source chips, pick
  one up with `Enter`, walk to a knob and `Enter` again. A knob that moves
  shows `◆` and its reach in the source's colour. `A` lists what moves the
  knob: `Enter` holds a row to change it, `m` mutes, `d` removes, `y`/`p`
  copies. With the mouse, drag a chip onto a knob.
- **The four macros** come mapped: tone opens the filter, morph moves both
  tables, width spreads the unison, speed quickens LFO 1.
- **Draw an LFO**: on an LFO's page press `e`. `h`/`l` pick a point,
  `Enter` holds it, `h`/`l`/`j`/`k` move it, `,`/`.` bend the line after
  it, `a` adds a point, `d` deletes one. Or click and drag with the mouse.
- **Bring your own table**: on an oscillator's page press `i` and choose a
  `.wav`, a `.wt` or an `.mp3`. Wavetable files from other synths say how
  long their waves are; a file that doesn't asks you (2048 is usual). An
  MP3 can start a few points late (MP3 encoders pad the start), which
  shifts every wave a little, so use a WAV for tables when you have one. A
  long file shows its progress as it comes in; `Esc` stops it. The table
  knob then reads `USER:` and the name; turning it goes back to the factory
  tables, and `u` brings yours back. Choosing another patch drops your
  table too (`u` brings it back with the old patch). `w` writes the table
  to your library (the `wavetables` folder in Phosphor's folder) under a
  name you type, as a WAV other wavetable synths can read; a name another
  table already has is never written over — yours gets the next free one.
- **Edit a table**: on an oscillator's page press `e`. It opens on the
  wave you are hearing. `h`/`l` pick a wave, `Enter` holds it to draw:
  `h`/`l` walk across it carrying the level, `j`/`k` raise and lower it.
  `a` copies the wave, `d` deletes it (it asks), `y`/`p` copy and paste,
  `J`/`K` move it, `n` makes it full and centred, and `f` fills the copies
  after a wave with a smooth fade to the next one — draw a wave, add a few
  copies, draw the last, then `f` on the first. Or draw on it with the
  mouse. Every change undoes.
- **Your song keeps your tables**: they are saved beside it, so it opens
  the same anywhere. A table that can't be found keeps its place in red and
  plays the Basic Shapes table until you bring it back with `i`.

### Sampler

| Instrument | Type | Voices | Sounds | Description |
|-----------|------|--------|--------|-------------|
| **Sampler** | Sample playback | 64 | yours | 88 pads, one per piano key, eight sounds stacked on each with their own tune, trim, reverse and mute; per-pad trigger, poly, choke group, round robin, pitch, ADSR, level, pan, root and keytracking; a trim strip with a zero-crossing snap and a key that
hugs the sound; **keys mode**, where stretches of keys become chromatic zones playing one sound from a root; and resampling — record any instrument in the box onto a pad, free or cut to whole bars; and **chop** — cut a recording across the keys at its hits (kicks, snares or hats), on a beat grid, or into even slices |

64 is the number of voices allowed to sound at once, across the whole
instrument rather than per pad; the pool behind it holds 80, so a voice that
gets cut has somewhere to finish its fade. The per-pad limit is `poly`, which
runs 1–8 and counts *hits*.

### Drum Rack

| Kit | Character |
|-----|-----------|
| **808** | Rebuilt on the service-notes circuit values — 49.4 Hz bridged-T kick, 238/476 Hz snare, one shared free-running six-oscillator metal bank |
| **909** | The hybrid it really is — analog kick/snare/toms/rim/clap, and hi-hat, ride and crash as 6-bit 18 kHz samples |
| **707** | A PCM machine, not an analog one — sampled character through post-converter analog envelopes |
| **606** | Its own seven analog voices, built from the service-notes component values |
| **777** | 808/909 bass + creative FM/ring-mod/wavefolder sounds |
| **tsty-1** | Warm vintage, tape-saturated, reel-to-reel character |
| **tsty-2** | Acoustic modal — Bessel membrane modes, multi-phase envelopes |
| **tsty-3** | 88 unique sounds — every note a distinct synthesis |
| **tsty-4** | Extended hats/snares with long decays, varied synthesis methods |
| **tsty-5** | Resonator-based — impulse exciter into tuned bandpass filters, wire-coupled snares |
| **LinnDrum** | 15 recordings through a mu-255 companded 8-bit converter; tuning is the read clock, so pitch and length move together |
| **DMX** | 11 recordings making 15 sounds, companded 8-bit, per-card pitch trimmer at half an octave |
| **SDS-V** | Five analog modules — triangle VCO, noise and click through a 4-pole SSM2044, ramp VCAs that stop rather than fade |
| **727** | The 707's converter with the Latin voice set: congas, bongos, timbales, agogo, cabasa, maracas, whistles, quijada, star chime |
| **CR-78** | Pre-808 Roland analog — a snare with no oscillator in it at all, one LC band-pass for every metal voice, and the metallic beat |
| **basement** | Basement Twelve — dusty, boom bap-inspired drums through an SP-1200: 12-bit, 26 kHz, pitched down by dropping samples, each sound leaving by its own output filter |
| **platinum** | Platinum Era — eighty-eight produced, mastered 2000s-style hip hop and R&B one-shots across all the keys of a piano: kicks, snares, claps, closed and open hats |
| **backline** | Platinum Backline — Platinum Era's companion: eighty-eight 808s, toms, hand percussion, rims, snaps, shakers, cowbells, triangles, chimes and cymbals across all the keys of a piano |
| **lofi** | Lo-Fi — dusty, warm, laid-back drums: forty-seven sounds, from knocking kicks and dark, roomy snares to worn hats, a shaker and found sounds |

Past `lofi`, the `kit` knob goes on into drum kits you made yourself on a
sampler — see [Your own drum kits](#your-own-drum-kits--space-then-small-w-on-a-sampler).

The jazz, funk and studio kits have been retired. A song or preset that used
one opens on LinnDrum, which plays the same drum parts, and the bottom bar
says so once.

#### Basement Twelve

Twenty dusty, boom bap-inspired sounds, laid out from middle C (C4) upwards by family:

| Keys | Sounds |
|------|--------|
| C4–D#4 | four kicks: dusty knock, round funk, punchy, sub |
| E4–A4 | crack snare with room, fat pitched-down snare, ghost snare, rimshot, cross-stick, clap on a snare |
| A#4–C#5 | closed, pedal, half-open and open hi-hat |
| D5–D#5 | ride and crash |
| E5–G5 | shaker, tambourine, conga, vinyl stab |

The usual drum notes play the matching sound too — kick on C2 (36), snare on
D2 (38), hats on F#2/G#2/A#2 (42/44/46), clap, side stick, crash, ride and
tambourine — so the sequencer's lanes and MIDI files work straight away. The
closed and pedal hats cut off the open ones. There are no toms; those notes
are silent.

Velocity goes all the way down to a ghost note: velocity 40 is about 18 dB
under a full hit, so soft snares on the off-beats sit right back in the
groove. `tune` on the bd, sd, mt, cy and rd strips is the sampler's pitch
slider — pitch and length move together.

#### Platinum Era

Eighty-eight drums in the style of the sample packs 2000s hip hop and R&B
was made from — recorded, layered, compressed and mastered loud, not
drum-machine voices. One sound on every key of a piano, A0 to C8, each family
in one run, and in every run the lowest key is the shortest, tightest sound
and each key up is longer or bigger:

| Keys | Sounds |
|------|--------|
| A0–B1 | 15 kicks: punch, knock, sub-thump, round, layered, felt-ping, clicky, slammed, chirp, dirty, octave-sub, air-push, overdriven, long-boom, live-room |
| C2–C4 | 25 snares: tight-crack, clipped, thud, swept, resonant, fat-comb, dark-ring, fm-wood, snappy, rimshot, live-wires, coupled, noise-fm, stacked, gated, squeezed, ringing-head, spring, wire-modes, sizzle, plate, soft-mallet, bright-layer, deep-tom, far-room |
| C#4–A5 | 21 claps: tight-dark, muffled, saw-gate, four-hands, crushed, palm-body, bright-snap, squashed, crowd, classic, cupped, warm-room, flutter, diffused, layered, closing-tail, breath, flam-plate, rising, dark-plate, hall |
| A#5–B6 | 14 closed hats: tight, stick-tick, air, digital, dark-fm, two-plates, trashy-comb, bright-fm, shimmer, lo-fi, chatter, ringing-plate, beads, closing |
| C7–C8 | 13 open hats: trashy-ring, gated-bands, high-modes, pulse-metal, gated-plates, swell, air-tail, loose-plates, cascade, trash-fm, band-layers, dual-comb, wash |

The kit names its main sounds — kick sub-thump, second kick slammed, snare
stacked, second snare dark-ring, clap classic, closed hat bright-fm, pedal
hat tight, open hat gated-plates — and those are the ones a part reaches for.
Every note outside the keyboard is silent.

The kit has one hi-hat: any closed hat cuts a ringing open hat off, and so
does another open hat. Claps cut nothing, so you can stack one on a snare.

The panel names its strips by family — `kick lvl`, `snar tun`, `open dcy`
— and the piano roll names its keys by sound: `kick 3`, `snare 12`. (The
same goes for Platinum Backline and Lo-Fi.) The `level` knobs on the kick,
snare, clap, hat and open hat strips mix the five families. `tune` on the
kick and snare strips is a sampler's pitch slider — pitch and length move
together. `decay` on the kick, hat and open hat strips shortens each
sound: from the middle of the knob up you hear the whole sound (the knob
reads `full`), and turning it down fades it out sooner (it reads how much
is kept). Velocity reaches down to a ghost note, as on Basement Twelve, and
every velocity is its own take, a little different from its neighbours, so
a part played with feel never repeats one waveform; the same hit at the
same velocity is always the same sound, so an export matches what you
heard.

#### Platinum Backline

Everything around the drums, made the same way as Platinum Era: 808s,
percussion and metal in the style of the 2000s one-shot folders. Load
Platinum Era on one drum rack for the kick, snare and hats, and Platinum
Backline on another for the 808 line, percussion and cymbals. One sound on
every key, A0 to C8, each family in one run from its shortest, tightest
sound up to its biggest:

| Keys | Sounds |
|------|--------|
| A0–F#1 | 10 808s: short, clean, reese, rectified, knock, sine, glide, octave, saturated, slide |
| G1–A#1 | 4 toms: stick-tom, analog-tom, ringing-tom, round-tom |
| B1–D#4 | 29 percussion: tick, knuckle, tink, pop, bongo, woodblock, agogo, log, scrape, jingle-thump, dayan, ting, comb-drum, kalimba, crack-room, frame-thump, shekere, tumba, temple-block, droplet, udu, tabla, ching, vibraslap, tongue, rain-stick, sleigh-bells, cuica, taiko |
| E4–A#4 | 7 rims: hoop-click, stick-knock, bright-rim, hollow-shell, deep-rim, ringing-hoop, room-rim |
| B4–C#5 | 3 snaps: dry-snap, palm-snap, plate-snap |
| D5–C6 | 11 shakers: seed-pod, egg, sand-tube, cabasa, maraca, long-tube, caxixi, two-way, rattle, jingles, rolled |
| C#6–D6 | 2 cowbells: stick-bell, hollow-bell |
| D#6–A6 | 7 triangles: muted-tick, pin, small-bar, soft-beater, bent-rod, big-bar, swinging |
| A#6–D#7 | 6 chimes: swipe, four-bars, wind, bowed-bells, glissando, bell-tree |
| E7–A#7 | 7 crashes: splash, china, fm-crash, bloom, crash, hall-crash, mallet-swell |
| B7–C8 | 2 rides: ping-ride, bell-ride |

Most of the 808s are tuned to C1 (two to G1, one to C2); `tune` on the bd
strip retunes them all to your song's key. An 808 cuts a ringing 808 off, so
two never pile up, and a triangle cuts a ringing triangle, as a hand mutes
one. Nothing else cuts anything.

The kit names its parts by what does each job in a beat: its kick is an 808
(sine, and glide as the second), its hi-hat is the shakers (egg closed,
seed-pod as the pedal, rolled open), its clap is the palm-snap, with its rim
(hoop-click), low, mid and high toms (analog-tom, round-tom, ringing-tom),
crash (crash) and ride (ping-ride). It has no snare — use Platinum Era for
that.

Each family has its own strip: bd the 808s, lt the toms, mt the
percussion, ht the chimes, rs the rims, cp the snaps, cb the cowbells, cy
the crashes, rd the rides, oh the triangles and ch the shakers (sd has
nothing on it). `level` mixes them, `tune` is a sampler's pitch slider
where the strip has one, and `decay` shortens sounds the way it does on
Platinum Era. Velocity reaches down to a ghost note, and every velocity is
its own take.

#### Lo-Fi

Forty-seven dusty, warm, laid-back drums, made the same way as Platinum
Era: every sound tuned against the measurements of real lo-fi and boom bap
one-shots, its tape roll-off, softer squeeze, wow, dust and room built in
where those recordings have them. Each family sits together from C2 (the
usual kick note) upwards, shortest and tightest first; every other note is
silent.

| Keys | Sounds |
|------|--------|
| C2–A2 | 10 kicks: clipped-knock, knock, dusty-sub, box-thud, beating, felt, boom-bap, old-sampler, long-sub, boom |
| A#2–B3 | 14 snares: comb-body, rim-crack, cardboard, crisp, flam, breath, head-wires, muffled, sizzle-top, dusty-crack, warm-body, crack-room, buzz, dark-room |
| C4–C#4 | finger-snap, and a clap: slow-hands |
| D4–C5 | 11 closed hats: crushed, gated-dust, tick-thump, record-hat, worn, noise-fm, over-bass, airy, dark-plate, loose-comb, soft-fm |
| C#5–D5 | 2 open hats: chatter, worn-open |
| D#5 | shaker: beads |
| E5–A#5 | 7 found sounds: sticks, knock-thump, jingle, swipe, slosh, coins, key-ring |

The kit names its main sounds, so a new sequencer track on it starts with
rows that play them: the kick is old-sampler (beating second), the snare
flam (cardboard second), the clap slow-hands, the hats worn, crushed as the
pedal and chatter open, and the rim sticks.

Any hat, closed or open, cuts a ringing open hat off; the shaker cuts
nothing. `level` on bd, sd, cp, ch, oh and rs mixes the kicks, snares, snap
and clap with the shaker, closed hats, open hats and found sounds. `tune` on
bd and sd is a sampler's pitch slider, and `decay` on bd, ch and oh shortens
sounds the way it does on Platinum Era. Velocity reaches down to a ghost
note, and every velocity is its own take.

### Patch Highlights

**DX7** (1,024 voices in 32 banks of 32): the eight original factory cartridges
— `ROM1A`, `ROM1B`, `ROM2A`, `ROM2B`, `ROM3A`, `ROM3B`, `ROM4A`, `ROM4B` —
followed by twenty-four themed banks (`EPIANO 1`, `EPIANO 2`, `BASS 1`,
`BASS 2`, `BRASS 1`, `BRASS 2`, `STRINGS`, `PADS 1`, `PADS 2`, `LEADS 1`,
`LEADS 2`, `ORGANS`, `BELLS 1`, `MALLETS`, `PLUCKS`, `PERCUSS`, `SYNTH 1`,
`PERCUSS2`, `ORCHESTR`, `FM MIX 1`, `PERC FX`, `FM MIX 2`, `TEXTURES`,
`ELECTRO`). Includes `E.PIANO 1`, `MARIMBA`, `SYN-LEAD 1`, `BASS    2`,
`BASS    1`, `TUB BELLS`, `BRASS   1`, `STRINGS 1`, `HARPSICH 1`, and the novelty
voices shipped alongside them (`TAKE OFF`, `WASP STING`, `..GOTCHA..`).
Pick a bank with the `bank` parameter, then a voice with `patch`;
stepping `patch` stays in the bank and `H`/`L` steps banks on the same voice
number (see [Programs and banks](#programs-and-banks)).


**Jupiter-8** (64 patches): the factory bank in Roland's own 8x8 numbering — `11 NEG SYNC`,
`13 JUICY FUNK`, `15 CARS SYNC`, `17 HAMMER LEAD`, `24 MELLOW RHODES`, `31 LO STRINGS`,
`45 PIPE ORGAN`, `51 TRAIN CHUG`, `57 TOMITA CHIME`, `63 KLINGONS`, `64 MUSIC OF THE SPHERES`,
`66 SOLAR WINDS`, `71 FAT FIFTHS`, `87 UPRIGHT BASS` and the rest. Names, numbers, voice modes
and character follow the original factory patch sheets; the parameter values are voiced to match
Roland's published description of each patch.


**Odyssey** (44 patches): Bass, Funk, Sync Lead, Bells, Pad, S&H, Zap, Hawkshaw Funk, Bennett Atmos, Numan Cars, Sci-Fi Wobble, Percussive Pluck, Thick Lead, Filter Sweep, Noise Hit, Duo Split, Snare Drum, Kick, Resonance, Squelch, Growl, Wind, Wah Bass, Stab, Buzz, Flute, Tremolo, Siren, Brass, Organ, Conga, Tom, Clap, PWM Bass, Violin, Oboe, Choir, Trombone, Marimba, Alarm, Robot, Whistler, Sitar, Theremin

**Juno-60** (56 factory patches, in the instrument's own seven banks of eight):

- **Bank 1** — 11 Strings 1, 12 Strings 2, 13 Strings 3, 14 Organ 1, 15 Organ 2, 16 Organ 3, 17 Brass, 18 Phase Brass
- **Bank 2** — 21 Piano 1, 22 Piano 2, 23 Celesta, 24 Mellow Piano, 25 Harpsichord 1, 26 Harpsichord 2, 27 Guitar, 28 Synthesizer Harp
- **Bank 3** — 31 Bass 1, 32 Bass 2, 33 Clavichord 1, 34 Clavichord 2, 35 Pizzicato Sound 1, 36 Pizzicato Sound 2, 37 Xylophone, 38 Glockenspeil
- **Bank 4** — 41 Violine, 42 Trumpet, 43 Horn, 44 Tuba, 45 Flute, 46 Clarinet, 47 Oboe, 48 English Horn
- **Bank 5** — 51 Funny Cat, 52 Wah Brass, 53 Phase Combination, 54 Reed 1, 55 Popcorn, 56 Reed 2, 57 Reed 3, 58 PWM Chorus
- **Bank 6** — 61 Synthesizer Organ, 62 Effect Sound 1, 63 Effect Sound 2, 64 Space Harp, 65 Funk, 66 Space Sound 1, 67 Mysterious Invention, 68 Space Sound 2
- **Bank 7** — 71 Percussive Sound 1, 72 Percussive Sound 2, 73 Whistle, 74 Effect Sound 3, 75 UFO, 76 Space Sound 3, 77 Surf, 78 Synthesizer Drum — the bank whose sound source is the VCF oscillating on its own

Names and spellings are Roland's, Glockenspeil included.

**B3 Organ** (28 programs, upper B set shown):

- **Players' sounds** — Jazz Trio 88 8000 000, Gospel Shout 88 8000 008, Blues 88 8800 000, Memphis Soul 88 8630 000, Onions 88 8800 000, Hard Rock 88 8000 000, Whiter Shade 80 0808 000, Soul Jazz 88 8110 000, Modern Jazz 88 8400 080, Gospel Comp 86 8600 006, Full Organ 88 8888 888, Ballad 00 8000 000, Theatre Tibia 80 0800 000, Bossa 80 0000 000, Prog Pad 33 6866 330, Bright Flutes 80 0008 888, Big Chords 84 8848 448, Groove 88 8804 664, Dark Rock 88 0000 000
- **The B-3's own preset keys**, each with the lower manual's preset of the same key — Stopped Flute, Dulciana, French Horn, Salicional, Flutes 8' & 4', Oboe Horn, Swell Diapason, Trumpet, Full Swell

**Juno-106** (128 factory patches, two groups of eight banks of eight):

- **A1** — A11 Brass, A12 Brass Swell, A13 Trumpet, A14 Flutes, A15 Moving Strings, A16 Brass & Strings, A17 Choir, A18 Piano I
- **A2** — A21 Organ I, A22 Organ II, A23 Combo Organ, A24 Calliope, A25 Donald Pluck, A26 Celeste, A27 Elect. Piano I, A28 Elect. Piano II
- **A3** — A31 Clock Chimes, A32 Steel Drums, A33 Xylophone, A34 Brass III, A35 Fanfare, A36 Strings III, A37 Pizzicato, A38 High Strings
- **A4** — A41 Bass Clarinet, A42 English Horn, A43 Brass Ensemble, A44 Guitar, A45 Koto, A46 Dark Pluck, A47 Funky I, A48 Synth Bass I
- **A5** — A51 Lead I, A52 Lead II, A53 Lead III, A54 Funky II, A55 Synth Bass II, A56 Funky III, A57 Thud Wah, A58 Going Up
- **A6** — A61 Piano II, A62 Clav., A63 Frontier Organ, A64 Snare Drum, A65 Tom Toms, A66 Timpani, A67 Shaker, A68 Synth Pad
- **A7** — A71 Sweep I, A72 Pluck Sweep, A73 Repeater, A74 Sweep II, A75 Pluck Bell, A76 Dark Synth Piano, A77 Sustainer, A78 Wah Release
- **A8** — A81 Gong, A82 Resonance Funk, A83 Drum Booms, A84 Dust Storm, A85 Rocket Men, A86 Hand Claps, A87 F X Sweep, A88 Caverns
- **B1** — B11 Strings, B12 Violin, B13 Chorus Vibes, B14 Organ 1, B15 Harpsichord 1, B16 Recorder, B17 Perc. Pluck, B18 Noise Sweep
- **B2** — B21 Space Chimes, B22 Nylon Guitar, B23 Orchestral Pad, B24 Bright Pluck, B25 Organ Bell, B26 Accordion, B27 FX Rise 1, B28 FX Rise 2
- **B3** — B31 Brass, B32 Helicopter, B33 Lute, B34 Chorus Funk, B35 Tomita, B36 FX Sweep 1, B37 Sharp Reed, B38 Bass Pluck
- **B4** — B41 Resonant Rise, B42 Harpsichord 2, B43 Dark Ensemble, B44 Contact Wah, B45 Noise Sweep 2, B46 Glassy Wah, B47 Phase Ensemble, B48 Chorused Bell
- **B5** — B51 Clav, B52 Organ 2, B53 Bassoon, B54 Auto Release Noise Sweep, B55 Brass Ensemble, B56 Ethereal, B57 Chorus Bell 2, B58 Blizzard
- **B6** — B61 E. Piano w/Tremolo, B62 Clarinet, B63 Thunder, B64 Reedy Organ, B65 Flute / Horn, B66 Toy Rhodes, B67 Surf's Up, B68 OW Bass
- **B7** — B71 Piccolo, B72 Melodic Taps, B73 Meow Brass, B74 Violin (high), B75 High Bells, B76 Rolling Wah, B77 Ping Bell, B78 Brassy Organ
- **B8** — B81 Low Dark Strings, B82 Piccolo Trumpet, B83 Cello, B84 High Strings, B85 Rocket Men, B86 Forbidden Planet, B87 Froggy, B88 Owgan

A48, A64, A65 and A66 were made for unison; A26 and A31 to be played an
octave up, A83 an octave down, and A81 as low chords.

**Little Phatty** (100 patches, ours rather than Moog's — the Stage II's factory
*names* are printed in its manual but no published source gives the parameter
values behind them, so the bank is original and named in our own voice, weighted
towards bass the way the real one is):

- **Moog bass** — Taurus Deep, Sub Anchor, Round Bass, Bass Pillar, Thumb Bass, Wood Bass, Rubber Bass, Octave Bass, Muted Bass, Fifth Bass, Tri Sub, Pulse Bass, Sine Floor, Dub Weight, Slide Bass, Sequence Lo, Fat Unison, Bass Bloom
- **Overload** — Growl Bass, Tarmac, Coal Face, Snarl, Fuzz Anchor, Grit Stack, Overdriven, Bark Bass, Diesel, Torn Paper, Anvil Bass, Bad Weather
- **Sync** — Sync Lead, Sync Scream, Sync Sweep, Hard Reset, Sync Bell, Sync Buzz, Sync Whistle, Sync Stab
- **Lead** — Solo Saw, Reed Lead, Glass Lead, Whistle Top, Portamento, Brass Lead, Ribbon Lead, Flute Solo, Nasal Lead, Octave Lead, Vox Lead, Cut Lead
- **Wave morph** — Morph Drift, Half Saw, Between, Wave Wash, Slow Morph, Pulse Width, PWM Strings, Thin Ice, Wave Chase, Shape Shift, Morph Bass, Tri To Saw
- **Sample and hold, and effects** — Random Steps, Sample Hold, Computer, Alarm, Siren, Radio Chirp, Wind Tunnel, Static, Bleep Bloop, Sonar
- **Slope** — 2 Pole Bass, 1 Pole Pad, Open Ladder, Leaky, Bright 12dB, 6dB Lead, Half Ladder, Slope Swap
- **Pluck and percussion** — Zap Pluck, Clav Pluck, Wood Block, Kick Drum, Tom Hit, Blip, Marimba, Snap Bass, Dry Tick, Bell Pluck
- **Drone** — Self Osc, Slow Swell, Held Tone, Deep Drone, Air Pad, Ghost Pad, Filter Wash, Long Fifth, Choir Mono, Night Hum

**Rhodes** (26 patches, by instrument rather than by factory number — a Rhodes
has no patch memory):

- **Mark I** — MK1 Stage, MK1 Bright, MK1 Mellow, MK1 Bark, MK1 Ballad, MK1 Funk, MK1 Bass
- **Suitcase** — SC Classic, SC Tremolo, SC SlowTrem, SC Deep, SC Warm, SC 88
- **Mark II** — MK2 Stage, MK2 Tight, MK2 Dark, MK2 Suitcase
- **Dyno** — Dyno, Dyno Bell, Dyno Ballad, Dyno Bright
- **Character** — Bell Tine, Hard Bark, Soft Silk, Woody, Growl Bass

**Prophet-6** (all 500 factory programs, decoded from Sequential's own SysEx
release rather than recreated, in the instrument's five banks of one hundred):
`Brassed Off`, `Thick Low Brass`, `Jupiter Bass`, `Old School House Org`,
`TwinCity Kitty`, `Slow S&H Pad`, `It's a Prophet...6!`, `Oberheim`,
`JarreHead`, `Saw Sync Lead`, `Vox Felicities`, `War of the Worlds`,
`Wub Acid`, `Circus Triangles`, `Prophet Six String`, `Mass Effect`,
`T8 Piano` and the rest — including the forty `P5` programs, Sequential's own
ports of the original Prophet-5 factory bank. Pick a bank with `bank`, a
program with `program` — stepping the program stays in its bank (see
[Programs and banks](#programs-and-banks)).

**TEO-5** (all 256 factory programs, decoded from Oberheim's own SysEx release
rather than recreated, in the instrument's sixteen banks of sixteen):
`It's an Oberheim`, `Sync Growl`, `Weeping Wah`, `Bandpass Arp`,
`Bouncy Min9`, `Quintuple Mono`, `OB-X  S & H`, `OB-8 SoftSweep`,
`Ring Laboratory`, `Super Notch`, `Carillon`, `Phat Boi`, `2001 Choir`,
`Lofi Pad`, `Fields Pad` and the rest, each filed under the category the
instrument files it under — pad, lead, bass, poly, keys, string, pluck, bell,
arp, brass, voice, organ, perc, tuned perc, sfx. Pick a bank with `bank`, a
program with `program` — stepping the program stays in its bank (see
[Programs and banks](#programs-and-banks)).

---

## Features

**Audio Engine**
- Real-time audio via cpal (CoreAudio, WASAPI, ALSA)
- Lock-free audio thread — zero allocations, zero mutexes in the hot path
- Per-track instrument instances with independent processing
- Per-track and master VU metering via atomic shared state, on a dB scale
- Follows the output device: renders natively at whatever sample rate and block
  size the device is already set to, so nothing is resampled on the way out.
  `--sample-rate` and `--buffer-size` override it on request, and a device that
  refuses says so rather than letting the engine drift out of tune with the
  stream
- Gain-staged for chords, not single notes — every instrument is sized so a
  two-handed voicing at full velocity still has headroom
- Soft saturation on each instrument, transparent below its knee, replacing the
  hard clip that used to turn loud chords into a square wave
- Stereo-linked master limiter at -1 dBFS with a non-finite guard, so nothing
  above full scale and no NaN can ever reach the audio device

**Synthesizers**
- **Phosphor Synth**: the house synth, and the one instrument here that models nothing — the best ideas from three machines instead. Four oscillators mixed on a vector square, each an analog shape or one of 16 generated wavetables; a four-pole Moog-style ladder that self-oscillates and keeps its bass loss; a driven mixer ahead of it; two LFOs, two envelopes and a six-slot modulation matrix of eleven sources against ten destinations. Each oscillator can also be handed a **wave sequence** — a step list of waveform, length, crossfade, pitch and level that it walks on its own clock, the Wavestation's defining trick — so the timbre evolves rhythmically with no envelope doing it. Patches can be keymapped, so a single patch holds a whole drum kit built from the same oscillators and filter as the pads
- **DX7**: all 256 original factory voices, decoded from the ROM cartridge dumps and played on a 6-operator engine modelled on the YM21280/YM21290 chipset — all 32 algorithms decoded from the hardware table (including the multi-operator feedback loops in algorithms 4 and 6), log-domain envelopes with the hardware rate curve and its distinct attack shape, coarse/fine/detune frequency on the real parameter grid, keyboard level and rate scaling, global LFO with six waveforms and two-stage delay, and a per-voice pitch envelope
- **Jupiter-8**: the full front panel — dual VCOs with sync and exponential cross-modulation, switchable 12/24 dB IR3109 filter with resonance to self-oscillation, non-resonant HPF, two independent ADSR envelopes, LFO with four waveforms and a two-stage delay, portamento, and 4 voice modes (Solo/Unison/Poly1/Poly2). Envelope times follow Roland's published 1 ms-10 s specification; filter corners, LFO taper and keyboard follow are measured rather than approximated
- **ARP Odyssey**: the full front panel — two VCOs with coarse and fine tuning over the panel's 20 Hz-2 kHz range, hard sync, per-oscillator pulse width and PWM, two frequency-mod inputs each, a keyboard switch that drops VCO-1 into the LFO range, the sample-and-hold mixer with its own sources, clock and lag, an XOR ring modulator sharing a fader with white or pink noise, all three filter revisions (12 dB 4023 SVF / 24 dB 4035 ladder / 24 dB 4075 Norton) on one 16 Hz-16 kHz sweep and each resonating to self-oscillation, a non-resonant HPF, three filter modulation slots, VCA gain and drive, and both envelope generators — the ADSR and the AR — with their own sliders and their own LFO-repeat gating. Envelope times follow ARP's published 5 ms-10 s specification and the pitch pads are mapped to pitch bend and the modulation wheel
- **Juno-60**: the full front panel — LFO rate/delay, DCO with PWM depth and a 3-position PWM mode (LFO/MANUAL/ENV), saw/pulse/sub/noise and a 16'/8'/4' range switch, 4-position HPF, IR3109-style 24 dB/oct resonant VCF with env polarity, LFO and keyboard follow, ENV/GATE VCA, shared ADSR, and BBD stereo chorus (I / II / I+II). Envelope taper, LFO rate taper, filter corner frequencies and chorus rates are calibrated against measurements of the hardware rather than approximated. All 56 factory patches are the instrument's own, transcribed from Roland's published patch charts. A keyboard's pitch wheel bends a whole tone and its mod wheel brings the LFO in on the pitch, as the 60's bender lever does
- **Juno-106**: all 128 factory patches as the instrument's own patch-dump bytes, and an engine built the way the instrument is — one CPU computing every control voltage on a 4.23 ms tick, 236 times a second, modelled in its own integers: fourteen-bit envelopes with a straight attack and multiplied decay and release (including the CPU's truncating multiply, which is why long releases end in a straight line), a triangle LFO whose rate comes in whole ticks, a delay that holds then fades in, portamento, and the VCF's CV sum of slider, envelope, LFO, keyboard and bender. Between ticks the analog voltages ramp as the voice board's sample-and-holds do, so the quickest attack is the 106's 4.2 ms click; the DCO's sawtooth rises (the 60's falls) and takes a new pitch only at the start of a cycle. One high-pass after the six voices, its position 0 the +10 dB bass shelf; the IR3109 ladder and the BBD chorus shared with the Juno-60, at the 106's own settings; POLY 1, POLY 2 and unison; the bender's DCO, VCF and LFO MOD sliders on the pitch and mod wheels. Each of the firmware's tables is written as the formula that makes it, checked against published measurements of real units
- **Rhodes**: a physical model rather than a sample set, because velocity on a Rhodes changes the *spectrum* and a layered sample set is three photographs of that. A hammer strikes a tine — a steel cantilever, so its overtones are inharmonic, at 6.27, 17.5, 34.4 and 56.8 times the fundamental — and those overtones die far faster than the fundamental does, which is why the attack is a bell and the sustain is almost a pure tone. The tine is paired with a tonebar in an asymmetric tuning fork, so the sustain undulates as energy crosses between them. Sustain per register comes from measured Q values on a 1974 Mark I, interpolated rather than fitted: E flat 2 at 3.88 s, E flat 3 at 1.50, E flat 4 at 1.56, E flat 5 at 1.11, E flat 6 at 0.45 — not monotonic, and left that way. The bark is the pickup: the coil senses the flux gradient where the tine happens to be, and that gradient is an odd function of the tine's offset from the pickup axis, so **voicing** — moving the tine's rest position, the adjustment a technician actually makes — takes the fundamental and every odd partial away and leaves the second partial dominant, exactly as the literature describes. Struck harder the tine swings further into that nonlinearity, so velocity changes the timbre through the pickup rather than through a brightness knob. Felt dampers on release, none above the sixth octave as on the real action, sustain pedal, and the Suitcase's stereo tremolo — which is a pan between two amp channels, not an amplitude modulation
- **Prophet-6**: six voices of the whole front panel, and **all 500 factory programs**, decoded from `P6_Programs_v1.01.syx` — Sequential's own SysEx release of July 2015 — and shipped as 63 KB of the instrument's own bytes with a documented byte map, the way the DX7's cartridges are. Neither manual publishes an offset table and no open-source Prophet-6 editor exists, so the map was established against the bank itself; three of its modulation-destination bits are corrections to the obvious reading, and the argument for each is at `raw_offset`. Per voice: two oscillators that morph continuously triangle→sawtooth→pulse with the pulse width symmetric about the square, a triangle sub-oscillator an octave under oscillator 1, white noise, hard sync (oscillator 1 is the slave), oscillator 2's low-frequency and keyboard switches, and an independent slow random walk per oscillator per voice for slop. Two resonant filters in series — a 2-pole high-pass and a 4-pole low-pass in the **SSM2040 lineage of the Rev 1 and Rev 2 Prophet-5, not a Moog ladder**: its resonance stage is compensated, so where the Little Phatty's ladder loses 15.5 dB of bass at full resonance this one gains 6.5, a 22 dB gap that is measured against the ladder in the rack rather than asserted. One filter envelope with an independent bipolar amount and velocity switch at each filter, an amplifier envelope, and an LFO whose five shapes carry the manual's own polarity (triangle and random bipolar, sawtooth and square positive only) and reach audio rate. **Poly mod** is the section this instrument exists for: the filter envelope and oscillator 2 as bipolar sources into oscillator 1's frequency, waveshape and pulse width and into both filter cutoffs, all at the sample rate, so oscillator 2 into the low-pass really is audio-rate filter modulation. Unison stacks one to six voices with chord memory; the six key-assign modes; aftertouch to six destinations; analog stereo distortion with rails rather than a makeup gain; and Effect A and Effect B in series carrying the OS 1.0 effect lists, of which the two delays and the chorus render and the phasers and reverbs are stored, selectable and passed through until the effects milestone connects them

- **Little Phatty**: the Stage II's whole front panel, plus the eight per-preset parameters Moog put in its Advanced Preset menus. The headline is the **wave control**: each oscillator morphs continuously from triangle through sawtooth through square to a skinny pulse, and the positions between the four labelled shapes are real waveforms rather than crossfades of two others — the oscillator is one trapezoid whose rise, top, fall and bottom move with the knob, band-limited by polyBLAMP at all four corners, and WAVE is a modulation destination because it is voltage-controlled on the hardware. Hard sync with a sub-sample-accurate reset; a transistor ladder whose slope switches between 6, 12, 18 and 24 dB/octave by tapping the ladder rather than shortening it, so a two-pole Phatty still resonates as players describe; pre- and post-filter asymmetric overload with the documented +6 dB at full; two ADSRs with the three gate modes (legato on, legato off, envelope reset); a pitch wheel whose two directions are ranged independently; the one-bus modulation matrix with its six sources, four destinations and the secondary destination the menu adds; constant-rate glide measured against the manual's own five-seconds-across-the-keyboard figure; low, high and last-note keyboard priority; and velocity on the filter and nowhere else, which is most of why an LP feels the way it does. Every range is the manual's — 20 Hz to 16 kHz cutoff (audibly darker than a vintage Moog's, as Sound On Sound notes), 1 ms to 10 s envelopes, 0.2 Hz to 500 Hz LFO, ±7 semitones on oscillator 2
- **Drum Rack**: 19 kits — circuit-accurate 808/909/707/606/727/CR-78, companded-PCM LinnDrum and DMX, the analog SDS-V, the creative 777, the warm tape-saturated tsty series, the dusty, boom bap-inspired Basement Twelve through a modelled SP-1200, Platinum Era's eighty-eight produced, mastered 2000s one-shots, its companion Platinum Backline's eighty-eight 808s, percussion and cymbals, and Lo-Fi's forty-seven dusty, warm drums

**Sampler**
- 88 pads, eight sounds on each, loaded from WAV or recorded off any
  instrument in the box; `K` turns the same bed into chromatic zones, so one
  sample can play a whole keyboard — see
  [its section below](#sampler--a-sound-on-every-key)

**Fingers — the practice room**
- A generative jazz-piano technique trainer over your own instruments — see
  [its section below](#fingers--the-practice-room)

**Session Management**
- Save/load projects as `.phos` files (human-readable JSON)
- `Ctrl+S` quick save, `Space+S` save under a name, `Space+O` open — saving and
  opening are both a **file picker**: a list of the projects folder, walked with
  the same keys, so nothing has to be typed from memory. The save picker adds a
  name line; the folder it writes into is the folder on the screen
- Saves all tracks, instruments, synth parameters, clips, MIDI notes, transport settings
- A kit, a patch or a cartridge is stored by **which one it is**, not by where its
  knob sat: a knob position only names a patch while the bank is the size it was
  when the session was written, and reopening on a different instrument is the
  kind of wrong that looks perfectly reasonable
- Atomic writes prevent file corruption
- One projects folder: `<app dir>/sessions/`, whatever directory you started
  phosphor from. Saving opens on it and opening opens on it — the save and the
  list are the same folder by construction, so what you saved is in what you
  are shown. See [Where files live](#where-files-live)

**User Presets** — see [Presets and favourites](#presets-and-favourites--your-sounds-in-every-song-w--spacef)
- `w` on any instrument's panel (or `Space` then small `w`) opens a preset browser for it;
  `W` saves without it
- Every instrument has its own bank, the drum rack and every plugin included — the whole
  parameter block, including the factory patch it was dialled in from, and a plugin's own
  state
- Every song on the computer sees the same presets: save a sound in one song, load it in
  the next
- One human-readable file per instrument (`<app dir>/presets/<instrument>.json`),
  atomic writes, so a DX7 preset can never be offered to a Juno
- Presets sit beside the factory tables rather than extending them, so adding one
  cannot move a patch index stored in a saved session
- A preset saved against a different panel — wrong instrument, wrong number of
  controls, or an older layout — is refused rather than loaded into the wrong holes
- A kit, a patch or a cartridge is stored by **which one it is**, the same as a
  session stores it, so a preset saved on the 909 opens on the 909 after the rack
  has grown a kit rather than on whatever now sits at that fraction of the knob
- Listed A to Z, `/` finds one, `n` renames; up to 10,000 per instrument, 32 characters
  per name

**Favourites**
- `*` stars any sound — a factory patch, a library bank's patch, your preset, your kit —
  and `Space` then capital `F` lists every star of every instrument in one place
- Kept by name (synth, bank, patch), so a bank that grows never moves a favourite; one
  whose sound has gone shows red and keeps its place

**Undo/Redo**
- `u` undoes the last action, `Ctrl+R` redoes (`Ctrl+Z` and `Ctrl+Y` too)
- Works for everything that changes the session: notes and highlights, yanks
  and pastes, clips and whole tracks, knobs on any panel, the effect chain,
  recorded takes, loop-section cuts and stamps, sequencer patterns, and the
  sampler — a sound removed from a pad comes back with its audio, and a zone
  comes back with the keys it covered
- A sweep of one knob, or a whole run of trim nudges, folds into a single step
- Full track restoration on undo (instruments, params, clips, audio routing)
- 100-action undo stack
- `Space+Z` lists every step and moves the song to any of them — see [Undo history](#undo-history--spacez)

**Themes**
- 17 built-in color themes, three of them high contrast (see [Themes](#themes))
- `Space+V` cycles themes instantly
- Theme choice persists across sessions (`<app dir>/config.json`)

**MIDI**
- Every connected MIDI device at once, and devices plugged in or pulled out while it runs
- Lock-free SPSC ring buffer for MIDI-to-audio routing
- Sample-accurate MIDI event processing
- Note-on/off, CC, pitch bend support
- Per-track MIDI routing — only the selected track receives input
- Overdub recording with loop-based merge

**TUI**
- Animated splash screen with shimmering aquamarine/violet dot-matrix art
- 17 color themes with full UI coverage, dark and light
- Vim-style navigation (j/k/h/l, Enter, Esc)
- Space menu (spacevim-inspired leader key)
- Per-track color coding, VU meters, mute/solo/arm controls
- Synth parameter panel with real-time adjustment and patch selection
- Instrument config tab for deeper parameter access
- Piano roll with horizontal scroll, playhead, column/row highlighting
- Note-level edit mode with per-note select, move, transpose, and stretch
- Quantize with strength, swing and note ends, remembering the played timing;
  a swing groove per clip; legato, chop, strum, humanize, fit to scale and
  more ([Note tools](#note-tools--quantize-swing-groove-legato-strum-q--))
- Clip locking with move, stretch, trim, and collision detection
- Transport with BPM, loop region, metronome, recording
- Send A/B buses and master track
- Clean terminal restore on exit and panic

**Architecture**
- Workspace of eight crates — seven libraries and the `phosphor-studio` binary — with a clean dependency graph
- Modular file structure — app, UI, and state split into focused sub-modules
- Shared domain models via atomics (no locks between threads)
- Command channel pattern for UI-to-audio communication
- Plugin trait for instruments and effects — same interface for built-in and third-party
- 2,047+ tests covering DSP, MIDI, engine, mixer, navigation, and persistence, run on Linux, macOS and Windows in CI

---

## Adding a track — Space then small a

`Space` then small `a` opens the add browser over the song. Everything you can add is in
one place:

- **The families**, down the left: **Recent**, **Favourites**, **Synths**,
  **Drums** (the drum kits, then the ones you saved yourself), **Samplers**, **Plugins** (your CLAP and VST3
  instruments) and **Tracks** (an audio track, the step sequencer, an
  external synth on MIDI, a group).
- **The instruments** of the open family, in the middle. The synths are
  grouped by how they sound, each with its number of patches and a few words
  about it.
- **A card**, on the right: what the instrument is like, a picture of its
  envelope, its patches, and what it is good for.

How to use it:

- `j`/`k` move. `h`/`l` move between the columns.
- `Enter` adds the instrument on its first patch, right after the track you
  are on (inside its group, if it is in one). The new track is armed, so you
  can play it straight away. One `u` takes it back.
- `l` on an instrument opens its patches. `Enter` there adds it on that
  patch.
- `/` searches the instruments, the kits and every patch name as you type —
  `bass` finds the bass patches on every synth. While searching every letter
  types, so the arrows move. `Esc` clears the search; a second `Esc` closes.
- `*` stars the row as a favourite — an instrument, a kit (yours too) or one
  patch. Favourites are kept on this computer, like the theme, and are the
  same list as `Space` then capital `F` — your starred presets show here too.
- `1`–`4` add one of your last four adds again. Before you've added
  anything, `1` is an audio track, `2` the Phosphor Synth and `3` a drum
  kit, so `Space` then small `a` `1` makes a track to record your voice.
- `Esc` closes. The browser opens where you left it next time.

On a small terminal the card folds into two lines at the bottom. A sampler
pad's `i` opens the same browser, with only the synths and the kits, to pick
what the pad records from.

## Presets and favourites — your sounds in every song (`w`, `*`, Space+F)

Made a sound you like? Keep it, and use it in any song on this computer.

**Save it.** On the instrument's panel (`Space` `3`, the `[inst]` tab) press
`w`. The preset window opens on that instrument's sounds. `Enter` on the top
row, type a name, `Enter`. That's it — the sound is now in every song.
`W` does the same without the window: it saves over the preset the track is
playing (it asks first), or asks for a name.

**Load it.** In any song, on the same instrument, press `w` and pick it with
`j`/`k` and `Enter`. One `u` takes it back. The patch control then reads
`user: your name`, and so does the track's row.

- Every instrument has presets: every built-in synth, the drum machines, the
  sampler's two globals and your CLAP and VST3 plugins (with the plugin's own
  state, so its samples and modes come back too).
- The list is A to Z. `/` finds one as you type, `n` renames, `d` deletes
  (it asks).

**Star it.** `*` on the panel stars the sound it is — the factory patch it is
on, any patch in the big library banks, or your preset — and `*` again takes
the star off. A star never saves anything: if you turned knobs since, the bar
tells you `W` saves your changes. `*` works in the preset window and the add
browser too, and a click on a row's star does the same.

**Find your stars.** `Space` then capital `F` opens the favourites (so does
the Space menu's **favourites** row): every star of every instrument, grouped
by instrument. The add browser's **Favourites** family is the same list.

- `Enter` on a sound of the instrument this track plays loads it here and
  keeps the list open, so you can try the next one.
- `Enter` on another instrument's sound adds a new track with it, after the
  one you are on. `a` always adds a new track. One `u` undoes either.
- `d` takes a star off (it asks). `/` finds by name, bank or instrument.

Stars are kept by name — the instrument, the bank and the patch — so new
banks never move one. If a sound goes away (a preset you deleted or renamed
outside Phosphor), its star turns red and keeps its place until you take it
off. Presets live in `<app dir>/presets/`, favourites in
`<app dir>/favourites.json`; both are yours to back up.

## Dream Synth — your sounds, split across the keys

One keyboard, several synths: a bass in your left hand and a lead in your
right, two pads stacked, or the hardware synths in your room, all from one
MIDI keyboard. The Dream Synth starts empty; its banks and patches are
yours, and they are the same in every song on this computer.

**Make a patch.** `Space` then small `a`, **Synths**, **Dream Synth** (under
*your own*). The `[inst]` tab opens on its panel.

1. `k` to the bank row, `a`, type a name (say *Live set*), `Enter`.
2. `j` to the patch row, `a`, name it (*Split*), `Enter`.
3. `j` to a layer row, `a`: the add browser opens on your favourites. Pick a
   sound — or any synth's patch, or **Tracks** · **External synth** for a
   hardware synth — and `Enter`. Up to four layers.

**Split it.** Each layer has a row: `sound`, `keys`, `plays`, `vel`, `vol`,
`pan`, `ped`. `h`/`l` walk the row, `Enter` holds a cell:

- `keys` — `h`/`l` move the low edge, `H`/`L` the high edge. Or press `r`
  and play the lowest key, then the highest.
- `plays` — where on the synth the zone lands: `h`/`l` a semitone, `H`/`L`
  an octave. A bass under C3 can play two octaves up; your keys keep their
  pitch when you move the zone.
- `vel` — a velocity range: soft plays one layer, hard another.
- `vol`, `pan`, `ped` (whether the sustain pedal holds it), and `m` mutes.

The keyboard under the table shows each layer's zone; the keys you hold
light up.

**On stage.** `[` and `]` step patches from any row, and notes you are
holding ring on through the change. A program change from your controller
picks patch N+1 in the bank (a bank select first picks the bank). Teach a
footswitch **next Dream patch** in the map (`Space+c`). `v` is the stage
view: the patch's name large, the next one, and every zone labelled.

**Hardware synths.** `Enter` on a hardware layer's sound sets its port,
channel and program — sent whenever its patch is chosen. Freeze and
bounce can't hear hardware; record it on an audio track.

**Every song, and your songs safe.** Banks live in `<app dir>/dream.json`.
A song keeps its own copy of the patch it plays, so an old song always
sounds as it did. Change the patch in another song and this one says
*library has a newer version*: `U` takes it, `W` saves this song's version
over it (it asks). Every change undoes with `u`.

## The library — search every sound (Space then capital L)

Looking for a sound and don't know which synth has it? Press `Space` then
capital `L` and start typing. The library holds every sound in Phosphor:
every synth's patches (the big library banks too), your presets, the drum
kits (yours too), the effects' sounds and your plugins.

- Type a few words — `warm pad`, `acid`, `dx7 bass`. Each word can match the
  name, the synth or the bank, so `pad` finds patches in the pad banks too.
- Typos are fine: `brsas` still finds the brass.
- The best matches come first: the exact name, then names that start with
  what you typed, then the rest. Your favourites and the synth on this track
  come first among equals.
- `↑`/`↓` move (every letter types, so `j`/`k` do too — use the arrows or
  `Ctrl+J`/`Ctrl+K`). `Tab` narrows the list to synths, drums, effects,
  instruments, your own sounds or your stars.

**Load it.** `Enter` works like the favourites: a sound for the instrument
this track plays loads right here and the library stays open, so you can try
the next one. Any other sound gets a new track after this one. `Ctrl+T`
always makes a new track. An effect's sound (a `flange`, a limiter's `punch`)
goes onto that effect on this track, or adds the effect if the track has
none. One `u` undoes any of them.

**Star it.** `*` stars the sound under the cursor (it never types). With
nothing typed, the library shows what you loaded from it, then your stars.
`Esc` clears the line; a second `Esc` closes. From the add browser's or the
favourites' search, `Ctrl+F` takes what you typed to the library.

## Plugins — CLAP and VST3

Phosphor plays the CLAP and VST3 instruments and effects you already have.

**Add one.** For an instrument, press `Space` then small `a` and open the **Plugins**
family. For an effect, open a track's effect menu (`a` in `[trk fx]`)
and go to its last row. The first time, Phosphor scans for plugins and shows
its progress; `Esc` stops it. In the add browser `/` narrows the list; in
the effect menu's list, type to narrow it. `j`/`k` (or the arrow keys) move,
`Enter` picks. The ones you used last sit at the top.

**Where it looks.** The usual folders for your system — on a Mac
`~/Library/Audio/Plug-Ins/CLAP` and `…/VST3` and the same under `/Library`;
on Linux `~/.clap`, `~/.vst3`, `/usr/lib/clap` and `/usr/lib/vst3`; on
Windows the Common Files `CLAP` and `VST3` folders — plus every folder in
`CLAP_PATH`. Installed something new? Pick **rescan** at the bottom of
the list — it counts the list's own kind, `1 instrument · 2 skipped` — or
press `s` on the audio setup card (`Space+G`). A file that will not load is
listed under the rescan row with the reason, and is tried again on the next
scan.

**Play it.** A plugin's controls are an ordinary Phosphor panel: `j`/`k`
pick one, `h`/`l` turn it (`H`/`L` stride on an effect's), `Enter` holds
it, `u` undoes, and `M` teaches it to a knob on your controller — on an instrument or an
effect, and the knob keeps its control even if an update reorders the
plugin's. Values read the way the plugin writes them ("-6.0 dB", "Saw").
On a long panel, `/` finds a control as you type its name: the arrows go
to the next match, `Enter` keeps it, `Esc` goes back. Controls a plugin
keeps hidden or read-only are left out. `Space` then small `w` (or `w` on the panel)
keeps presets of the panel and the plugin's own state, a bank for each plugin;
loading one builds the plugin again from that state. Plugin windows do not open — the panel is
the plugin. What a plugin prints for its makers never draws over the
screen: it goes to `phosphor_debug.log` when Phosphor runs with
`PHOSPHOR_DEBUG=1`, and nowhere otherwise (macOS and Linux).

**Latency.** Some plugins delay their sound — a look-ahead limiter, a
linear-phase EQ. One that does says so ("1.5 ms delay") when you add it
and beside its name in its panel, and Phosphor holds every other track and
bus back to match, always, so the mix stays in time. Exports start on the
song's first sample all the same, and the metronome is held back with the
music. The audio setup card (`Space+G`) shows how late the whole mix is
heard, and recordings — audio and MIDI — are placed with that in mind. The
track you are playing live (the armed one your keyboard plays, or an armed
audio track you are monitoring) skips the hold-back while the transport is
stopped or recording, so it stays playable; during playback every track
stays in time. The count-in's click waits for the plugin delay too. A
bypassed plugin is out of the path, and out of the reckoning. Two things
are not compensated yet: a sidechain key, and the sends of a track in a
group whose own effects add delay.

**Saved with the song.** The song keeps each plugin's own state, so it opens
sounding the same, and an export builds its plugins fresh from that state.
If a plugin is not installed when you open a song, its slot keeps its place,
red and silent, until it is back — nothing is lost.

**When one crashes.** Scanning tries each file on its own, so a plugin that
crashes there is skipped, not Phosphor. Before a plugin loads into a song
with unsaved changes, a [saved version](#saved-versions--spaceu) is kept,
named `before <plugin>`. If a plugin takes Phosphor down while loading, the
next start offers to open that version, then asks before loading the plugin
again; one that crashes twice is skipped until you rescan. A plugin that
loads cleanly afterwards is forgiven.

---

## Saved versions — Space+U

Phosphor keeps copies of your song on its own, so a crash, a "quit anyway"
or a save over the wrong thing never costs you the work.

**When one is kept.** Every 5 minutes while the song has changed (not while
recording); every time you save over the song, the file being replaced is
kept as it was; just before a plugin loads; when you answer `y` to "open
anyway?" or "quit anyway?"; and just before you go back to an older one.

**Going back.** `Space+U` lists them, newest first — `today 14:32 · auto`,
`yesterday 23:05 · before Diva`. `j`/`k` to one, `Enter`, and `y` to "Go
back to 14:32? Ctrl+S puts it over neon" (only `y` goes back; `Enter` and
`Esc` leave the song alone). The song as it is now is kept too, and the
song becomes that version, still under
its own name and marked changed: `Ctrl+S` makes it the song, and the song as
it was is in the list as `before restore`. Going back is not an undo step —
it is a list of whole songs, and nothing in it is lost by choosing one.

**Where they are.** Beside the song, in a folder you can see:
`neon.phos` keeps them in `neon.versions/`, each a whole `.phos` named for
when and why — `2026-12-16 14.32.05 auto.phos`. They share the song's
recordings rather than copying them, so they take little room, and saving
never deletes audio a version still uses. In `Space+O` the song comes first
— the cursor starts on it — and `neon.versions/ — older saves` comes last;
opening a version from there goes back to it the same way. A song you have never saved keeps its versions in
`<app dir>/autosave/` until its first save moves them in beside it.

**What is kept.** The newest 20, and the last one of each day for two weeks.

**After a crash.** If Phosphor closed without quitting — a crash, a power
cut, a closed terminal — the next start offers the newest version kept
since the last save: "Phosphor closed unexpectedly · open the 14:32 copy?".
`y` goes back to it, `n` starts as usual.

A sampler take recorded since the last save lives only in memory until a
save writes it, so a version made before that save names it but cannot
bring its sound back. Save after recording takes you want to keep.

---

## Undo history — Space+Z

`u` takes back one step at a time. When the thing you want back is ten
steps ago, `Space+Z` lists every step instead, newest first:

```
history · 23 steps · 2 undone
  draw note                     redo  15 s
  move note                     redo  22 s
▶ mute                         ● now  40 s
  print into the clip                  3 min
  take                         saved   5 min
  …
  the song as opened
```

**Going to a step.** `j`/`k` to it (`g`/`G` for the top and bottom) and
`Enter`: the song moves there, as if you had pressed `u` or `Ctrl+R` that
many times, and the status bar says it once — `back 4 steps · a new edit
drops 4`. The jump is not a step of its own: the steps you passed stay in
the list, dimmed above now, and `Enter` on one (or `Ctrl+R`) goes forward
again. A new edit drops them, as it does after `u`. Going forward over a
step that brings a plugin back keeps a [saved version](#saved-versions--spaceu)
first, as loading a plugin always does, and says `loading <name>…`.

**What the rows say.** `● now` is where the song is; `saved` is the step
your last save left; the times are how long ago each step was made (on a
terminal narrower than 70 columns they are left out). The bottom row is the
song as you opened it — or "older steps forgotten" once more than 100 steps
have been made and the oldest have gone.

`u` and `Ctrl+R` still step one at a time with the list open, and `Esc` or
`Space+Z` closes it. While recording the list is only to look at: `u` still
scraps the pass in progress. For whole earlier copies of the song, not
steps, see [Saved versions](#saved-versions--spaceu) (`Space+U`).

---

## Sends, returns and the master

A **return** is a strip your tracks send some of their sound to — a reverb
or a delay that every track can share. A new song has two: **A**, with a
reverb in it, and **B**, with a delay. Their rows sit at the bottom of the
tracks pane, under your tracks, lettered **A** and **B**; the master is
**M**. Tracks are numbered **1**, **2**, **3**…, so a track and a return
are never taken for each other.

**Send a track to the reverb.** A track's third line reads like
`<C> A▇▍ B··`: the pan (`<C>` is the centre, `L20` is 20% left), then one
cell per send, each under its return's letter — a small bar for how much,
`··` when it is off. `h`/`l` to a send cell and its number shows (`A35`),
and the bar at the bottom says which return it feeds. `Enter` holds it,
then `h`/`l` turns it 1% at a time and `H`/`L` 10%. Or type the amount
while it is held — `35` and `Enter` is 35%, and lets the cell go — or
double-click the cell and type it. Drag the cell with the mouse to turn it. Sends read in percent:
100% is the whole track and 50% is about −12 dB. A track that also sends
to returns past B shows `+2` (or however many) at the end of the line:
`Enter` or a click on it opens all its sends. A send follows the track's
fader, so muting a track mutes its reverb too.

**Every send in one place.** The bottom of a track's effects rack (`Enter`
on its `fx` cell, then `j`) lists one row per return — `A rvb ▇▇▍····· 35%`
— and `+ new return`. `h`/`l` turn a send there, `H`/`L` in tens, `Enter`
or a digit types it, `d` closes it, and the mouse clicks, drags, scrolls
and double-clicks the rows. `y` copies all of a track's sends and `p`
pastes them on another track ("the same sends as the snare"). `+ new
return` makes a return and puts you on this track's send to it, ready to
turn up. `~` puts an LFO on a send, and `M` teaches it a knob.

**Change the reverb.** `Enter` on the return's `fx` cell (or `Space 3` on
its row) opens its effects — the same rack and panels a track has. `Enter`
on the reverb opens it; `b` bypasses it, `[` `]` reorder, `d` removes one,
`a` adds another. An effect you add to a return goes in 100% wet, because
the dry sound already arrives through the track. `Tab` shows the return's
page: every track that sends to it, and how much.

**Add, name and delete returns.** `a` on a return's row (or the master's)
adds a new return just above the master, with its effect menu open — pick
a reverb, a delay, a compressor; `Esc` leaves it empty. `Space a` → Tracks
→ **Return track** does the same. You can have eight. `n` names a return.
`d` (or `Space d`) deletes one: it asks first and says how many tracks
send to it, and `u` brings it back with its effects and every send. The
letters follow the order of the rows, so deleting A makes B the new A —
and every send still goes to the return it was turned up on.

**Put an EQ or a limiter on the master.** `Enter` on the master's `fx`
cell opens its rack, empty, with the add menu on it. What you put there
works on the whole mix, before the safety limiter, and is in every export.
To make the whole song loud, add the
[limiter](#limiter--make-a-track-or-the-whole-song-loud-without-going-over)
last on the master: its `A` aims the song at −14 LUFS.

**Return or master? The top line says.** A return's rack reads
`RVB · return A · send bus` across the top, the master's
`MASTER · whole mix`. An effect on a return is only heard through the
tracks' sends to it, so while no track sends to a return its rack says
`nothing sends to A`, and adding an effect there says so too. Turn up a
track's send to it, or put the effect on the master instead.

**The master strip.** Beside the master's rack is its page (`Tab` or `l`
to it): big left and right meters with the loudest peak, the safety
limiter (it holds the mix under −1 dBFS, always on, and shows how much it
takes off as GR), then the master's controls, one per line — `j`/`k` picks
one:

- **level** — `Enter` holds it, `h`/`l` turns it (`H`/`L` in fives), `Esc`
  lets go. Drag or scroll it with the mouse.
- **mute** — `Enter`, or `m` anywhere on the page.
- **mono** — `Enter` or a click (see below).
- **loudness** — how loud the mix is the way streaming services measure
  it: **M** (the last 400 ms), **S** (the last 3 seconds) and **I** (the
  whole pass, since you pressed play) in LUFS, and **TP**, the true peak
  between samples, red above −1 dBTP. `Enter` or a click measures again
  from now.

On a small screen the page keeps the meters and puts the reading on one
line: `-14.2 LUFS-S · -9.8 I · pk -1.0 · GR 0.4`. Under the controls,
`spc 4 · the whole mixer` (click it, or press `Space+4`) opens the mixer:
every strip side by side — see The mixer.

**Hear it in mono.** `Enter` on the master's `mono` cell (third line of
its row) plays the mix in mono, so you can hear what a phone speaker will
do to it. The bottom bar shows `-- MONO --` while it is on. It is only a
listening check: it is not saved, and exports stay stereo.

**Copy effects between strips.** In any rack, `y` copies the effect under
the cursor and `p` pastes it after the cursor on another strip — a track,
a return, a group or the master, settings and all. `Y` copies the whole
chain and `P` puts it on another strip, asking first if that would
replace effects already there. `u` undoes a paste.

**Pan a return, and send before the fader.** A return's third line has
its own pan (centre to start with) and a `pst` cell. `pst` means the
tracks send to it after their faders, so turning a track down turns its
reverb down too — what you want most of the time. `Enter` on it (or a
click) switches it to `pre`: the sends are taken before the faders, so
you can fade a track out and leave its reverb ringing, or build a
headphone mix. Mute and solo still silence a pre-fader send. A return
with effects in it keeps running even when nothing sends to it, the way
it does in other DAWs, so delete a return you don't use to save the
computer the work.

A return and the master are always heard: solo a track and you still hear
its reverb. Right-click a return's or the master's name for its menu.

## The mixer — every strip side by side (Space+4)

Press **`Space+4`** and the whole song stands up like a mixing desk: one
strip per track (numbered **1**, **2**, **3**…), then the returns (**A**,
**B**…), and the master (**M**) always at the right. Each strip, top to
bottom:

- its number and name, in the track's colour (solid on the strip you're on);
- **EQ** (in or out) and **LC**, a low cut that rolls off rumble below 80 Hz;
- **HIGH**, **MID** and **LOW** — the three tone knobs of a real mixer.
  HIGH lifts or cuts the top (12 kHz and up), LOW the bottom (80 Hz and
  down), MID a band in between whose frequency you choose (100 Hz to
  8 kHz). Each goes ±15 dB; the middle of the knob changes nothing;
- one row per send, with a bar and the amount (a return shows `pre` or
  `post` there instead);
- **PAN**, then **M**ute, **S**olo and **●** arm;
- the fader beside a tall left-and-right meter on one shared scale, so you
  can see the headroom at a glance. The dot above each meter turns red on
  a clip and stays red until you press play again. Under the fader: its
  level in dB, and the loudest peak since play.

The master strip shows how loud the mix is (LUFS short-term, integrated,
momentary), its true peak, how hard the safety limiter is working, the
mono check, and its own meter and fader.

**Moving and turning.** `h`/`l` go from strip to strip (`H`/`L` a page),
`j`/`k` up and down the controls of a strip. The control you're on stays
put as you move across, so you can run along every strip's HIGH. `Enter`
holds a knob or a fader: then `k`/`l` turn it up, `h`/`j` down, and the
capitals take bigger steps (3 dB of EQ, an octave of the MID frequency,
10% of a send, 6 dB of fader). `Enter` on a switch flips it. `Backspace`
puts the control back where a new strip has it. `m`, `s` and `r` mute,
solo and arm the strip you're on; `e` switches its EQ in or out (out keeps
your settings, so you can compare); `n` names the strip; `y` copies a
strip's EQ and `p` pastes it on another. `Esc` lets go, and `Esc` again goes back to the song.
Everything undoes with `u`.

**With the mouse.** Click a control to pick it, or a switch to flip it.
Drag a knob or a fader up to turn it up. Double-click puts it back to its
default. The mouse wheel turns the control you picked, and scrolls the
strips anywhere else.

**Small screens.** At 60×16 each strip shows its knobs as text (`H +2.5`)
and keeps its meter and fader; on a wide screen the knobs are drawn as
rings. When there are more strips than fit, `◂ 3` and `5 ▸` say how many
are off to each side.

The EQ comes after a track's effects and before its fader and sends, as on
a console, so your reverb hears the EQ'd sound. It is saved with the song
and is in every export. An EQ left flat costs nothing and changes nothing —
songs made before it existed sound exactly as they did.

## Export — the song as a file

Press **`Space`** then small **`b`**, then **`Enter`**. The song is written to
`~/Music/Phosphor/<song name>.wav` — a 24-bit WAV, from bar 1 to the end
of the last clip (or to the song's end mark, when it has one — see
[Sections](#sections)), with the reverb and delay tails left to ring out (until
the mix is silent, for at most 10 seconds — the card says if it had to cut
one). The result card says where the file went, how long it is, its loudest
peak and how loud it is in LUFS (the number streaming services use); `Enter`
goes back to the settings, `Esc` closes.

The panel opens on **▶ export**, so most of the time that is all there is
to it. To change something, `j`/`k` picks a row and `h`/`l` changes it:

| Row | Choices |
|-----|---------|
| `what` | **song** (bar 1 to the end — the end mark, when there is one — then the tail) or **loop brace** (exactly the brace, no tail — notes already held when the brace starts are still heard) |
| `files` | **one mix**, or **stems** — see [Stems](#stems--every-track-as-its-own-file) below. Not shown for midi |
| `format` | **wav 24-bit** · **wav 16-bit** (dithered, for CDs) · **wav 32-bit float** · **mp3** · **wav + mp3** (both from one render) · **midi** (the notes, not the sound — see [MIDI files](#midi-files--bring-a-song-in-send-one-out)) |
| `mp3` | 320, 256, 192 or 128 kbps — shown only when the format has an MP3 |
| `rate` | the song's own rate, 44.1 kHz or 48 kHz — not shown for midi |
| `to` | `Enter` opens a list on **▶ export here as …**: `Enter` there uses that name; `↓` to a folder and `Enter` walks in, keeping the name; type to change the name. There is no `/` typed path here — the list reaches every folder |

- **What you hear is what you get.** Muted tracks stay muted and a solo
  stays soloed — the panel warns you when any are. The metronome and the
  count-in are never in the file.
- **Nothing is overwritten without asking.** If a file is already there,
  it asks — `Overwrite song.wav and song.mp3?  y/n` for the pair. If any
  samples or recordings are missing (drawn red), it asks before exporting
  with them silent, and an audio export asks the same about plugins that
  will not load — `2 plugins missing (drawn red) — export without them?  y/n`.
  A track playing frozen audio that is up to date does not count. The
  headless export says so and goes on.
- Frozen tracks ring out in an export as they do when you play.
- **`Esc` cancels** and writes nothing; an older file of the same name is
  left exactly as it was. Quitting during an export does the same.
- The song keeps its export settings and its file name, so the next export
  is just `Space` then small `b`, `Enter`. The folder you picked is remembered for every
  song.
- An export plays the song faster than real time, on its own; playback
  pauses where it is while it runs, and you cannot export while recording.

### Stems — every track as its own file

For mixing somewhere else, or handing the parts to someone who mixes:
`Space` then small `b`, set `files` to **stems**, `Enter` on **▶ export**. You get a
new folder, `<song> stems/`, holding:

- `01 Drums.wav`, `02 Bass.wav`, … — each track you can hear, after its
  own effects, fader and pan. A **group** is one file: its tracks through
  the group.
- `A rvb.wav`, `B dly.wav`, … — each return something sends to, as its
  own file. The track files are dry: their reverb is in the return's.
- `Master.wav` — the whole mix, exactly as a normal export makes it.

Every file starts at bar 1 (or the brace's first bar) and is the same
length, so dropped into any DAW at the start they line up. They skip the
master's effects and its limiter — `Master.wav` has them — so the stems
added together are the mix before the master.

- A muted track, group or return gets no file. With a solo on, only the
  soloed tracks do (and the returns). A track with nothing on it gets none,
  and nor does an external synth: it plays in the room, not in the file.
- An existing folder is never touched: the next one is `<song> stems 2/`,
  and the `to` row shows which before you press `Enter`.
- One render makes them all, with one progress bar. `Esc` cancels and
  leaves no folder and no file.
- In a 16- or 24-bit format, a stem louder than full scale is clipped in
  its file (the limiter is not on stems); the card names it, and wav
  32-bit float keeps it whole.

**Without the screen** — over SSH, on a Raspberry Pi, or in a script:

```bash
phosphor --export song.phos song.wav        # or song.mp3, or song.mid
phosphor --export song.phos chorus.wav --range loop
phosphor --export song.phos song.wav --sample-rate 44100
```

It replaces the file if it is there, and renders at the song's own rate —
the one it was last played at, which the song keeps when you save — so it
writes the same file the export panel would (a song saved by an older
Phosphor renders at 48 kHz). An `.mp3` uses the song's saved bitrate.
`Ctrl+C` stops it and writes nothing.

---

## Clip loop — a clip that repeats its start (`o`)

Play a 3-bar riff across 12 bars without copying it four times:

1. Select the track, `h`/`l` to the clip, `Enter` to hold it.
2. `Shift+H` until the clip is the 3 bars you want to repeat.
3. `o` — the clip now loops. Nothing changes yet.
4. `Shift+L` out to 12 bars. The 3 bars play four times.

In the timeline the repeats are drawn dimmer, with a dotted line `┊` where
each one starts. The piano roll shows just the 3 bars (its header says
`loop 3 bars ×4`), and anything you change there plays in every repeat.

`o` again turns the loop off: the clip stays 12 bars long, the first 3 bars
play once, and any notes you had hidden by shrinking the clip come back.

Good to know:

- `Ctrl+H/L` (trimming the front) waits until the loop is off.
- Recording onto a looped clip folds what you play into the loop. If you
  keep playing past its end, the clip grows to hold it, still looping.
  A take that starts well before the clip, or runs into the next clip,
  turns the repeats into real notes instead.
- Shrinking the clip with `Shift+H` to less than one time round shortens
  the loop too, and `Shift+L` won't grow it back. Press `o` twice (off, then on) to make
  the loop the clip's whole length again.
- Notes you hid by shrinking are saved with the song, so they still come
  back after you reopen it.
- The loop brace's `y`, `x` and `p` turn the repeats they cut into real
  notes.
- Exports, freezes and MIDI files have every repeat in them.
- Audio clips can't loop yet.
- `u` undoes each step.

---

## Linked clips — one clip in several places (`D`, `Y`)

Put the same chorus riff in four places and fix a wrong note once:

1. Select the track, `h`/`l` to the clip, `Enter` to hold it.
2. `D` — a linked copy lands straight after it. Or `Y`, move to another
   spot or another track, and `p` (after a clip) or `P` (same bars).
3. Edit any copy. Every copy changes with it.

Linked copies show their number and a group letter, like `3≡A` (just `≡A`
when the clip is too narrow). Hold one and the others get a bright line
along their top, so you can see everywhere an edit will land. The piano
roll's header says `linked ×4`.

What every copy shares: the notes (hidden ones too, the ones a shrink
tucked away), the recorded controllers (mod wheel, pitch bend), the clip's
length, its loop, and what you record into it. What each copy keeps for
itself: where it sits. Move one with `h`/`l` and the rest stay put.

`c` on a held copy prints it as a clip of its own: it keeps the notes it
has, and its edits stay there from then on.

Good to know:

- `y`, `p` and `d` still make plain copies. Linking is only ever `D` or `Y`.
- If stretching or trimming one copy would make another run into a clip,
  nothing changes and the message says which clip is in the way.
- If a copy is on a frozen track, edits are refused until you unfreeze it
  (`F` on that track).
- Recording that runs past the end of a linked clip makes it a clip of its
  own, and the message says so.
- The loop brace's `y`, `x` and `p`, and stamping a section, make clips of
  their own. Moving sections with `J`/`K` keeps links, as long as no clip
  on that track crosses a section's edge; the message says when one did.
- `D` on the tracks pane (copying a whole track) gives the new track clips
  of its own.
- Printing MIDI effects into a clip (`c` on `[trk fx]`) unlinks that track's
  clips first.
- Deleting one copy deletes only that one.
- Audio clips can't link yet.
- Links are saved with the song. An older Phosphor opens the copies as
  ordinary clips.
- `u` undoes each step, even when the copies are on different tracks.

---

## Moving clips over other clips

Drag a clip anywhere: it passes over the clips in its way and lands where
you let go, on this track or another. While you drag, an outline shows
where it will land and the bottom bar says what it will cover.

**The clip you move wins.** Where it lands on another clip, the part it
covers is cut away; a clip wholly under it goes. The same is true of a
paste (`p`, `P`), a duplicate (`d`), a copy dragged with `Ctrl`, and an
edge stretched over a neighbour. One `u` gives everything back. A linked
copy is never cut: the outline turns red, and `c` on that copy makes it a
clip of its own.

**With the keys**, hold a clip with `Enter`:

- `h` / `l` move it a step of the grid. The grid follows the zoom: a beat
  at the default zoom, a bar when you zoom out with `Z`, finer with `z`.
- It stops once when it meets a neighbour, so clips butt up in one press.
  Press again to go in.
- `J` / `K` take it to the track below or above.
- A run of presses is one undo step. A neighbour it passes over comes back
  whole once it has passed.

**Several clips at once.** On a clip, `H` / `L` widens the selection to
the next clip. `Ctrl`+click adds or removes a clip (on a Mac,
`Shift`+click or `Option`+click, whichever your terminal passes through).
A drag on an empty
stretch of lane draws a box and selects every clip it touches. Then `y`
copies them all, `d` duplicates them after the last one, `Space d` deletes
them (it asks first), and a drag moves them together. `Enter` holds them
all for `h`/`l` and `J`/`K`. `Esc` goes back to one.

Held at either end of the lanes, a dragged clip scrolls the song a bar at a
time. `Esc` while dragging calls it off.

`J` / `K` on a selected clip that isn't held widens the selection to the
clip on the track below or above — the one sharing the most bars. Held,
`J` / `K` move the clips instead.

## Snap — clips on the grid, or free (`#`)

Clips snap to the grid when you move or stretch them, by the mouse or the
keys. The grid follows the zoom: `z` makes it finer, `Z` coarser.

**Choosing a grid.** Press `` ` `` in the tracks pane to step through the
grids, or pick one from the list: right-click a clip or a lane and choose
**grid ▸**, or press `Space` then `` ` ``.

| Grid | What it snaps to |
|---|---|
| auto | the finest of bar, beat, 1/8, 1/16 and 1/32 that fits the zoom (the default) |
| bar, 1/2, beat | bars, half notes, the song's beats |
| 1/8, 1/16, 1/32 | straight eighths, sixteenths, thirty-seconds |
| 1/4T, 1/8T, 1/16T | triplets: three in the time of two |

A chosen grid stays the same at every zoom, and the ruler shows it at its
right end (`grid 1/8T`) — click it for the list. Its lines are dotted in
on the lanes when you zoom in far enough to see them. Drags, the keys,
the razor and **paste here** all land on it. It counts from every bar
line, so a bar of 7/8 gets its own triplets. The grid is kept with the
song; older songs open on auto.

**The magnet.** When a clip's start or end comes within one column of
another clip's edge, the playhead, or either end of the loop brace, it is
pulled onto it — anything you can see on screen; a clip scrolled out of
view never pulls. Butting two clips together, or lining one up with a clip
on another track, needs no aim. The outline shows where it will land and
the bottom bar says what it meets: `move to A synth at beat 9 · meets clip
2`. Any further away, and the grid has it. With the keys, `h` / `l` stop
once at a neighbour, the playhead and the brace; press again to go on.

**Snap off.** Press `#` in the tracks pane (or `Space` then `#`). The ruler
says **snap off** while it is off. A dragged clip lands exactly where you
let go, and the keys move it one column at a time — zoom in with `z` for
smaller steps. Press `#` again, or click **snap off**, to snap again.

Snap is kept with the song. Songs made before it existed open with snap
on. It is a setting, like the metronome, so `u` doesn't undo it — but it
counts as an unsaved change, so quitting asks first.

There is no key to hold for a one-off free drag: your terminal keeps
`Shift`+drag for selecting text, and `Ctrl` / `Alt`+drag copy a clip.

## Right-click menu — what you can do here (`?`)

Right-click a clip, several selected clips, an empty stretch of lane, a
track's name, or the bar numbers over the lanes. A small menu opens at the
pointer with what you can do there. Each item shows its key, and does
exactly what that key does — same rules, same questions, one `u` to undo.
On a Mac, `Ctrl`+click opens it too (a `Ctrl`+drag still copies a clip),
if your terminal passes `Ctrl`+click through instead of showing its own
menu: in iTerm2 that is **Settings → Pointer → General → "^-Click
reported to apps, does not open menu"**; Terminal.app may show its own
menu, so use a real right-click (a two-finger click) there. Over SSH, the
rule follows the computer Phosphor runs on, not the one you type at: a
Mac reaching a Linux box keeps `Ctrl`+click for adding clips.

| Right-click on | The menu |
|---|---|
| A clip | cut `^X`, copy `y`, paste after `p`, duplicate `d`, linked copy `D`, split here `t`, split at playhead `S`, loop `o`, unlink `c`, fades `f`, fade to playhead `F`, open in clip view `Space 3`, snap `#`, grid ▸ `` ` ``, delete… `Space d` |
| Several clips | cut, copy, duplicate, snap, grid ▸, delete clips… |
| An empty lane | paste here `p`, new clip here (double-click), snap `#`, grid ▸ |
| A track's name | rename `n`, duplicate track `D`, mute `m`, solo `s`, arm `r`, freeze `F`, bounce to audio `b`, bounce in place… `B`, group `g`, delete track… `Space d` |
| A return's name | rename `n`, effects `Space 3`, mute `m`, pre-fader sends (`Enter` on `pst`), add return `a`, delete return… `Space d` |
| The master's name | effects `Space 3`, mute `m`, mono check (`Enter` on `mono`), add return `a`, open the mixer `Space 4` |
| A strip in the mixer (`Space 4`) | back to default `⌫`, EQ in or out `e`, low cut `LC`, copy EQ `y`, paste EQ `p`, mute `m`, solo `s`, arm `r`, effects `Space 3` |
| The bar numbers | loop this bar `Space l`, add section here `a`, song ends here `e`, snap `#`, grid ▸ `` ` `` |
| The ruler's tempo row (`Space t`) | tempo here… `a`, ramp to the next `r`, delete change… `d` |
| The ruler's time sig row | time sig here… `a`, delete change… `d` |
| The ruler's chords row | chord here… `a`, progression… `P`, track follows chords `f`, delete chord… `d` |
| An instrument's patch, or the bank over it | next bank `L`, previous bank `H`, next patch in bank `l`, previous patch in bank `h`, pick bank… (double-click: type its name, like `A2`), presets… `w`, save as preset… `W`, favourite on/off `*` |
| The strip over the piano roll | zoom in `z`, zoom out `Z`, whole clip or highlight `w`, go to bar… `G`, go to playhead `g`, previous clip `(`, next clip `)` |
| The piano roll's empty grid (or `?` in the roll) | quantize `Q`, quantize… `Space q`, played timing back, groove… `;`, octave up `}`, octave down `{`, fit to scale `F`, invert…, duplicate `D`, chop `t`, glue, legato `E`, reverse, strum…, overlaps…, humanize…, velocity…, select by… — see [Note tools](#note-tools--quantize-swing-groove-legato-strum-q--) |
| A take's row in the take lanes (`e`) | this take whole `w`, swipe from here `enter`, this take over the brace `t`, hear it alone `s`, print the comp `c`, delete take… `d` |

Right-clicking a clip that isn't selected selects it. Right-clicking one of
several selected clips keeps them all. **Split here** cuts at the pointer,
on the razor's grid. **Paste here** pastes at the pointer, on the grid.
**New clip here** starts on the bar you clicked, as a double-click does —
a new clip is a phrase of whole bars. With snap off, split here and paste
here land exactly where you clicked.

On the bar numbers, **loop this bar** puts the loop brace on that bar,
turns the loop on and opens the brace's editor (`Space l`), so `h`/`l` and
`H`/`L` stretch it from there. **Add section here** and **song ends here**
open the ruler (`Space t`) on that bar and press its `a` or `e`. On the
ruler's own rows, a right-click first puts the cursor on that row and bar,
and each item is that row's key there; its sections row has the bar
numbers' menu.

Move with `j` / `k` (or the arrows, or the mouse), press `Enter` or click
to run an item, or press the item's own key. `Esc` or a click outside
closes it. Right-click somewhere else and the menu moves there; right-click
where there is no menu and it closes. Items that can't run there — paste
with nothing copied, unlink on a clip that isn't linked — are dimmed.

**From the keyboard:** press `?` in the tracks pane for the menu of the
clip or track the cursor is on (`Shift+F10` and the Menu key work too, if
your terminal sends them). `Space` then `?` opens it from anywhere.

## Cutting clips — the razor (`S`, `t`)

Cut a long take into pieces, or split off the last bar of a riff:

1. Put the playhead where you want the cut.
2. Select the track, `h`/`l` to the clip.
3. `S` (capital S) — the clip splits at the playhead, to the nearest
   sixteenth.

The right half is selected after a cut, so you can move the playhead on and
press `S` again. It works on a held clip too.

To cut with the mouse, turn on the razor: `t` on the tracks pane, or click
the `✂` left of the bar numbers. The bottom bar says `-- RAZOR --`.

- Move the mouse over a clip: a dotted line shows where a click will cut,
  snapped to the grid. Click to cut. Keep clicking to keep cutting.
- Or use the keys: a red line marks the cut. `h`/`l` move it one grid step,
  `H`/`L` a bar, `j`/`k` to another track, and `Enter` cuts.
- The grid follows the zoom: `z` zooms in for finer cuts (down to 1/32),
  `Z` zooms out.
- `Esc`, `t` or the `✂` again turns the razor off. Clicking anywhere
  away from the lanes turns it off too, and the click does its usual job.

What a cut does:

- Notes stay in the half they start in. A note still ringing at the cut
  ends there, the way Ableton's split does it.
- Mod wheel and pitch bend split too, and the right half starts where they
  were at the cut.
- A recording keeps its sound in both halves. Played back, the cut can't be
  heard: the right half carries on from the very same sample.
- A looped clip is laid out as real notes first, then cut.
- The left half keeps the clip's number; the right half takes the next one.
- One `u` puts the clip back together.

Good to know:

- A linked clip can't be cut. Hold it, `c` makes it a clip of its own, then
  cut.
- On a frozen track you're asked to unfreeze it first.
- A cut right on a clip's edge does nothing, and says so.
- If the playhead isn't in the clip, `S` says so instead of guessing.
- Cutting while the song plays is fine: a note ringing across a cut the
  playhead has already passed stops there instead of hanging. The same
  goes for shrinking, trimming or moving a clip while it plays.
- Apart from a note ringing across the cut, a split song plays, exports
  and freezes exactly as it did before.

---

## Count-in — a bar of click before you record (Space+C)

Set a count-in and you get a bar or two of click before the recording
starts, so you can come in on time.

- **Set it** on the transport, right beside `click`: the `cnt` cell says
  `cnt:off`, `cnt:1`, `cnt:2` or `cnt:4`. Press `Space` then `C` (a capital
  C), or click the cell, to step it off → 1 → 2 → 4 bars. A right-click
  steps it back. On a small screen it shortens to `c-`, `c1`, `c2`, `c4`,
  but it is always there. The song remembers it.
- **Record from stopped.** Press `R` on a track, or arm recording
  (`Space+R`) and press play. The click counts the bars in, even with the
  metronome off, with beat 1 higher. Then play and record start together,
  right on the bar.
- **While it counts** the top bar says `● COUNT`, the big digits count the
  beats down in red, and the bottom bar says `-- COUNT-IN --`. `Esc` cancels
  it, and so do play, `R`, stop or the record switch. Nothing plays and
  nothing is recorded.
- **Come in a hair early?** A note you start just before the downbeat, and
  are still holding, is put on the downbeat.
- Play on its own never counts in. Pressing record while the song is
  already playing punches in right away.

---

## Keep what you just played (Space+K)

Phosphor is always listening. Play the keyboard without recording, and
when something good comes out, press `Space` then `K` — a capital K, because
a small `k` moves the menu's cursor. What you just played becomes a clip on
the track you played it to.

- **Stopped:** everything since your last three seconds of silence becomes
  a new clip at the playhead's bar, or the next free bar on the track, with
  your first note on the downbeat, at the song's tempo there.
- **Playing:** the notes land where you played them — everything since you
  last pressed play, up to 64 bars.
- **Looping:** the last time round the loop lands in the loop.

It always layers: nothing on the track is cleared, even in re-record mode.
Record quantize and the sustain pedal work just as they do in a recording.
One `u` undoes it and `Ctrl+R` puts it back; pressing `Space+K` again never
keeps the same notes twice.

The transport row's `keep` cell lights in the track's colour when there is
something to keep. `Enter` on it does the same as `Space+K`, and `M` there
teaches it to a pad or button on your controller. It reaches back ten
minutes and forgets when you open a song. Notes played while Phosphor is
learning (a chord, a progression, a zone's root, a sampler source) or in
the practice room are not kept.

---

## Long clips in the piano roll — zoom, the strip, go to a bar (`z`, `w`, `G`)

A clip of 16, 64 or 128 bars is as easy to get around as a short one.

- **Zoom.** `z` zooms in, `Z` zooms out, around the cursor — from one beat
  up to 128 bars, and then the whole clip. These are the same keys that
  zoom the lanes. The line over the roll says where you are:
  `bars 9-16 of 64 · zoom 8 bars`.
- **The whole clip.** `w` shows the whole clip. If you have notes
  highlighted, it shows just those. Press `w` again to go back to where
  you were.
- **The strip.** On a tall enough screen, a strip across the top of the
  roll shows the whole clip, with the part you're looking at boxed. Click
  the strip to jump there. Drag the box to move along the clip. Drag the
  box's left or right end to zoom. The mouse wheel over the strip zooms,
  and a right-click opens a menu with these keys.
- **Scroll with the mouse.** Swipe sideways on a trackpad, tilt the wheel,
  or hold `Shift` and turn it: the roll scrolls through the clip. The plain
  wheel still moves up and down the keyboard. `Ctrl` or `Alt` with the
  wheel zooms; some terminals keep `Ctrl`+wheel for their font size, and
  the wheel over the strip always works.
- **Go to a bar.** `G`, type the bar number, `Enter`. Bars are the song's
  bars, the same numbers the transport and the lanes show. The digits
  still jump to a column, as they always have — until you zoom out so far
  that one cell of the screen holds more than one grid step; then typing a
  digit asks for a bar instead.
- **Next clip.** `)` opens the track's next clip and `(` the one before,
  without leaving the roll. You can also click `◀` or `▶` beside
  `clip 2/5` at the top. Your zoom stays the same, and the lanes' cursor
  moves with you, so `Esc` lands on the clip you were editing.
- **Follow the playhead.** While the song plays, the roll turns the page
  when the playhead runs off the edge. Scroll by hand and it stays where
  you put it (the top line says `follow paused: g`); `g` or playing again
  brings it back. You can turn this off in the `[settings]` tab (follow).
- `Home` / `End` go to the clip's first and last column. `PgUp` / `PgDn`
  move a whole window, keeping a bar of what you were looking at.

Zoomed far out, one cell of the screen can hold several grid steps, so `h`
and `l` move a cell at a time and the snap grid stays as you set it. Zoom
in to place notes precisely. Zooming and scrolling only change what you
see, so nothing goes into undo and nothing is saved with the song.

## Chance — notes that sometimes play

Give a note a chance and it plays only some of the times the song reaches
it: a hi-hat that ticks now and then, a ghost note that comes and goes, a
fill that is never quite the same twice.

- **On a note:** open the clip, `Space+E` for edit mode, stand on the note
  and press `%`. Each press steps it down: 100 → 90 → 75 → 50 → 25 → 10, then
  back to 100. With notes selected they all take the cursor note's new value.
  The header shows the chance, and a note left to chance is drawn in a light
  shade.
- **On a step:** in the step grid, `%` on a step does the same. The step
  panel has a `chance` knob — `Enter` holds it, `h`/`l` move it by 5,
  `H`/`L` by 25. A chord step comes or goes whole.

Presses in a row undo in one `u`. `y`/`p` copy a note's or a step's chance
with it.

It is not random. Play the song again and the same notes play; each time
round the loop they change. An export, a freeze, a print (`c`) and a MIDI
file all hold the first time through, which is what you heard on the first
pass. Bouncing a pattern (`b`) keeps each step's chance on the clip's notes.

---

## Velocity lane — how hard each note plays

Velocity is how hard a note is hit. Notes in the piano roll are drawn
brighter the harder they are, and you can change it three ways.

- **On the grid:** stand on a note and press `,` for softer or `.` for
  louder (8 a press), `<` and `>` for bigger steps (24). With notes
  highlighted (`H`/`L`, `Shift`+`j`/`k`, or `Ctrl`-drag), they all move.
- **In the lane:** press `A`. A lane opens under the notes with a stem
  for every note, as tall as it is loud, and the lane takes the keys.
  `h`/`l` walk the columns, `k`/`j` make the column's notes louder or
  softer (`K`/`J` four times as far). With notes highlighted, `k`/`j` move
  all of them together, `r` draws a straight line from the first one's
  velocity to the last one's (a crescendo or a fade), and `d` puts them
  back to the default velocity. The label reads the value out:
  `vel 96`, or `vel 64–112 · 3 notes` when they differ. `A` gives the keys
  back to the notes, `Esc` closes the lane.
- **With the mouse:** click a column of the lane to set its notes — the
  top row is loudest, the bottom row softest — or drag across the lane to
  draw a line through every column you cross. While notes are highlighted,
  only they change, so you can shape one voice of a chord.

`[`/`]` switch the same lane to the mod wheel, pitch bend or aftertouch
(see Controller lanes). Each ride of the keys, each drag and each ramp is one
`u`. What you set is what plays, in the song and in an export.

---

## Note tools — quantize, swing, groove, legato, strum (`Q`, `;`, `?`)

The tools you reach for every day in the piano roll. Each one works on the
notes you've highlighted (`H`/`L`, `Shift`+`j`/`k`) or picked in note
editing (`Space` `e`) — or, with nothing picked, on the whole clip. Each is
one `u` to undo.

**Quantize.** `Q` pulls the notes onto the grid with your last settings.
`Space` `q` opens the quantize card: the grid (1/2 down to 1/32, and the
triplets), **swing** (50 is straight; `H`/`L` jump through the MPC's 54,
58, 62, 66 and 71), **strength** (how far of the way each note moves) and
whether the note **ends** snap too. The notes move as you turn the knobs,
so you hear it first; `Enter` keeps it, `Esc` puts everything back.

Every note remembers where you actually played it. So if 100% sounds too
stiff, quantize again at 70% — it works from your playing, not from the
last quantize — and 0% (or **played timing back** in the menu) gives you
the take exactly as you played it. Recorded takes remember too, even with
record quantize on.

**Groove — swing the whole clip.** `;` opens the groove card. Set a swing
(on 1/16 or 1/8) and a push of up to 30 ms, ahead of the beat or laid
back. The notes stay where you drew them on the grid; the clip *plays*
swung — and exports, freezes and MIDI files play it the same. The header
over the roll says `swing 62 1/16`; click it to change it. In the card,
`c` writes the groove into the notes for good. Record over a swung clip
and your notes play back exactly where you played them. The swing pairs
start again on every bar, so a 7/8 bar doesn't turn the rest of the song
inside out; the push stays the same number of milliseconds when the tempo
changes. Pushed ahead of the beat, a clip's first note starts just before
the clip — so with the loop brace starting exactly on that clip, the very
first note is heard on the way in rather than on each pass round.

**Pitch.** With a highlight, `{` and `}` move the notes an octave. With the
rows folded to the song key (`f`), `j`/`k` move them a step of the key.
`F` fits every note to the scale: the nearest note of the key — or of the
chord on the chord track where that note starts.

**Time.** `D` (or `Ctrl`+`D`) copies the highlight right after itself and
moves the highlight onto the copy, so `D` `D` `D` lays out a run. `t` chops
the highlighted notes at the grid (no highlight: the note under the cursor,
at the cursor). `E` is legato: each note held until the next one starts —
all of a chord's notes to the next chord.

**The notes menu.** `?` in the roll, or a right-click on its empty grid,
lists every tool. Besides the ones above it has **glue** (join notes of
one key that touch), **reverse**, **invert** (upside down, in the key),
**strum** (roll a chord, a few milliseconds a note), **overlaps** (cut
notes that overlap, per key or down to one line), **humanize** (nudge the
timing and velocity a little, like real hands), **velocity** (set or
scale) and **select by** (just the notes on one key, the loud ones, or
every second, third… note). A right-click on a note still deletes it.

---

## Euclidean rhythms — spread hits evenly with one knob

Pick how many hits a sequencer row has, and Phosphor spaces them as evenly
as they will go over the pattern. Three hits over eight steps is the
tresillo, five over eight the cinquillo, four over sixteen four on the
floor.

- **Hits:** on the step grid, `j` down to the row's panel, `h`/`l` to
  `hits`, `Enter` to hold it. `h`/`l` take a hit away or add one, `H`/`L`
  four at a time. The knob shows `5/16`: five hits over sixteen steps.
- **Rotate:** the `rot` knob next to it turns the whole row one step later
  (`l`) or earlier (`h`), wrapping round. On the grid `<` and `>` do the
  same from anywhere, on any row — handy for sliding a hat line off the
  beat.

Hits you already tuned keep their pitch, accent and chance; new hits copy
the row's first hit's note. It works on drum rows and synth rows alike.
The rhythm is written as ordinary steps, so you can edit any of them by
hand afterwards. A held sweep undoes in one `u`.

---

## LFO — a knob that moves by itself (`~`)

Make a filter breathe, a pan drift, a reverb swell in time with the song:

1. Put the cursor on a knob — a synth's cutoff, an effect's mix, a plugin's
   control, or a track's fader, pan or send.
2. Press `~`. The knob now wobbles: a sine, one cycle a whole note, 25% of
   the knob's travel either way.
3. Press `~` again to shape it. `j`/`k` pick shape, sync, rate, depth or
   phase; `h`/`l` turn it (`H`/`L` in bigger steps); `Esc` closes.

The knob stays yours. Turn it and the wobble follows; what you save, put in
a preset or undo is where you set the knob, never where the wobble happened
to be. The knob shows `∿` after its name and `▒` where the wobble has it.

- **Shapes:** sine, triangle, saw up, saw down, square, and s&h (a new
  level each cycle — the same levels every time the song plays).
- **Rate:** synced, from 8/1 (eight whole notes) to 1/32 with dotted and
  triplet values, or free, from 0.05 to 20 Hz. Each keeps its own setting
  when you flip sync.
- **Depth:** up to 100% either way; below zero turns the shape upside down.
- `m` mutes it (the knob sits still), `d` removes it (it asks), `y` copies
  its settings and `p` pastes them onto another LFO.

Every LFO on a track is listed in `[trk fx]`, under the effects: `Enter`
opens one, `m` mutes it, `d` removes it. A track holds eight. Switches and
selectors (a patch, a waveform) can't wobble, and the buses and the master
don't take LFOs yet. Exports and freezes move every knob the way you
heard it, at the same moments (every 32 samples), and every change undoes
with `u`. An LFO made on one instrument waits, shown in red, if the track
switches to another, and comes back when it switches back. One on a
plugin's knob stays on that knob after a plugin update moves it.

The LFO's panel draws two cycles of its wave, turned over when its depth
is; while the song plays a synced LFO, a dot shows where it is now.

---

## Automation lanes — knobs moving over the song (`A`)

Draw a fader fade-out, a filter sweep into the chorus, a reverb send that
swells, a mute that drops the drums for two bars — over the song, the way
every DAW draws automation.

1. On the tracks pane, press `A`. A lane row opens under every track.
2. `j` onto a track's lane and press `Enter`: the lane has the keys
   (`-- AUTOMATION --`). It starts on the track's fader; `c` picks another
   control — the fader, pan, sends and mute, the instrument's knobs, every
   effect's, a plugin's — with `/` to find one by name.
3. `h`/`l` walk along the grid, `k`/`j` raise and lower the value at the
   cursor (`K`/`J` in bigger steps). Each place you set is a point; the
   line between points is what plays.
4. `Esc` hands the keys back; `A` hides the lanes.

| Key | On a lane with the keys |
|---|---|
| `h` / `l` | walk the grid (`` ` `` sets it, `#` snaps) |
| `H` / `L` | jump to the point before / after |
| `k` / `j`, `K` / `J` | the value at the cursor, a point made there |
| `a` | a point on the line, where the curve already is |
| `Enter` | hold a point: `h`/`l` move it, `k`/`j` set it, `Esc` lets go |
| `,` / `.` | bend the segment after the point |
| `\|` | make that segment a step |
| `d` / `D` | delete the point / clear the lane (asks) — with the loop brace on, `d` off a point asks to delete the points in the brace |
| `y` / `p` | copy the point (or the brace's points), paste at the cursor |
| `[` / `]` | the track's other lanes |
| `Backspace` | play an overridden lane again |

With the mouse: click the lane to add a point on the line, drag a point to
move it (a row up or down is a small step, so the lane's height never
limits you), drag from an empty spot to draw a straight ramp, right-click a
point to delete it. Each gesture and each ride of the keys is one `u`.

**Turning an automated knob** takes it off its lane, as in Ableton: the
lane turns grey and says `off`, and an orange `auto` appears on the
transport. A turn — a key, a stride, a mouse drag, an endless encoder —
starts from where the lane had the knob, so nothing jumps. A value you
type, a controller knob or fader that sends where it sits, a Deck fader
or a drawbar pulled to a place goes where it is put: such a knob takes
over at its own position from its first move, with no pick-up to wait
for. `u` takes the turn back and gives the lane its control again; `Ctrl+R`
turns it once more. A pasted panel goes where it is put, and recalling an
effect's sound or character leaves its lanes playing. `Backspace` on the lane, a click on `auto`, or `Space` then a
capital `R` plays every lane again (`Space` then a small `r` is still
record). Starting the song does not; opening a song always plays what is
drawn. Loading a preset or picking a patch does not count as a turn: the
lanes keep playing.

An automated knob shows a red `•` after its name and draws where the lane
has it while the song plays; overridden, the mark turns to an amber `◦`.
The mixer marks its fader and pan the same way, and a mute lane lights
the `m` and `M` buttons where it has the track muted. Moving a section
(`J`/`K` on the ruler), stamping one, or the loop editor's `y`, `x` and
`p` take the lanes' curves along with the music, in one `u`. An
LFO on an automated knob swings around the lane. Points sit on beats, so
they follow tempo changes. Moving a clip leaves its track's automation
where it is (Ableton moves it with the clip; here the lane belongs to the
track). Exports and freezes play every lane as you hear it; a frozen track
keeps its synth and effect lanes in its frozen audio while its fader, pan,
sends and mute lanes stay live. Switches and selectors (a patch, a
waveform) can't be drawn yet, and the buses and the master don't take
lanes yet.

### Recording knob moves (`Space` then capital `A`)

Ride the filter while the song plays and keep the ride.

1. Press `Space` then a capital `A` (a small `a` adds a track). A red
   `touch` appears on the transport next to `rec` — a red `W` on a narrow
   screen (with the transport cursor there, `Enter` on that cell does the
   same).
2. Play the song (no need to press record) and turn anything a lane can
   draw — with the keys, the mouse, a learned controller knob, the Deck
   or the mixer's faders. Its lane is written as you go, drawn red, and
   made if it had none.
3. Stop. The whole run is one `u`. `u` while the song still plays throws
   away what this run wrote and keeps writing.

**Touch** goes back to what the lane had once you let go — the mouse button
up, or three quarters of a second with no move — ramping back over a fifth
of a second. **Latch** keeps the last value until you stop or the loop goes
round. `Space` then a capital `W` switches between them; Phosphor remembers
your choice. A mute switch holds each throw in both, and each `m` flips
what you hear: mute, unmute, mute again. Because a throw holds until the
next one, the loop's end or stop, a throw on a later pass round the loop
writes over the throws the pass before made after it — the lane turns red
over what it is replacing, and the bar says "holds to the next throw". Editing another track's lanes
while you write leaves your latch alone; moving a section ends every
write, as stopping does, and takes what you wrote along with the music.

A turn starts from what you hear, so nothing jumps; a typed value or a
controller knob goes where it is put — while writing, a knob on a lane
that is playing waits until you turn it through the value you hear
("turn up to pick it up"). The knob's own setting is left alone, so
deleting the lane gives back the sound from before. Only your hands are
recorded: a plugin settling its own value is not. A move lands where you
played it, timed the way recorded notes are. Each loop pass only
changes where you moved. A frozen track's synth and effect knobs can't be
recorded (unfreeze it first); its fader, pan, sends and mute can. Arming
is never saved: a song always opens with writing off.

---

## Device faces — see the sound, eight knobs at a time (`v`)

Open a synth or an effect and you see what it is doing to the sound, drawn
from the same maths that makes the sound: the filter's curve, the envelope's
shape, the LFO's wave, the EQ's curve, the compressor's curve with a dot
where your signal is hitting it.

1. Select a track and go to its `[inst]` tab — or `Enter` on an effect in
   `[trk fx]`.
2. You are on its **face** (`-- FACE --`): one big picture and eight knobs.
   The keys are the panel's: `j`/`k` picks a knob, `h`/`l` turns it down
   and up (`H`/`L` in bigger steps), `[`/`]` turns the page — OSC, FILTER,
   ENV, LFO… `~` puts an LFO on the knob, and on a synth `M` teaches it a
   controller's knob.
3. `Enter` types a value: `2.5k`, `300ms`, `-6`, or a word — `brass` finds
   a brass patch.
4. `{`/`}` goes to the device before or after: the instrument, then each
   effect, along the chain drawn across the top.

`v` swaps the face for the **panel**: every control at once, grouped as the
front panel groups them, with the pictures above — the one your cursor is
changing lit. Phosphor remembers which you like for each kind of device.

- **Faces:** Phosphor Synth, Juno-60, Juno-106, Jupiter-8, Odyssey, Little Phatty,
  Prophet-6, TEO-5, DX7 (its algorithm and its operators' envelopes), the
  B3 organ (its drawbars, a set a page — see [The B3 organ](#the-b3-organ)), EQ,
  compressor, reverb (a sketch of its decay, and it says so) and delay (its
  repeats). The Rhodes, the drums, the sampler, the tape and plugins have
  panels only.
- **On the panel:** `j`/`k` picks a control, `h`/`l` turns it (`H`/`L` in
  bigger steps), `[`/`]` jumps a section, `Enter` holds it and `Enter`
  again types a value.
- **The EQ** uses the same keys at every width: `j`/`k` a band, `h`/`l` its
  frequency, `H`/`L` an octave of it, `Enter` to hold the band and reach
  its gain, type, Q, slope and on switch. Its curve grows with the window.
- **The chain** in `[trk fx]` shows a small picture beside each effect, and
  while the `[inst]` tab is open the narrow `[synth]` column lists the
  panel's sections to jump between.
- **The Deck**'s eight column knobs turn the page the face shows.
- Every turn undoes with `u`. On a small screen the picture steps aside
  and the knobs fold into words.

---

## Motion — the screen moves with the music (Space+*)

While the song plays, the screen shows what you are hearing:

- **Sparks.** Each note the playhead strikes in the piano roll throws a
  spray of sparks — harder notes throw more — and the notes sounding glow. Sparks fly over empty grid
  only, so they never cover a note or the cursor.
- **A travelling glow.** On the lanes and in the song strip at the top,
  the clips playing glow just behind the playhead, so the light moves
  with the music.
- **SOUNDING.** The transport names the notes the track you are on is
  playing, and the chord when they make one: `SOUNDING Dm7  D3 F3 A3 C4`.
  Hold keys while stopped and it names those — handy for learning a chord.
- **Activity bars.** `■ DR ███▌` and its neighbours `IN`, `AU`, `FX` on
  the transport show how busy the drums, the instruments, the audio
  tracks and the effect returns are, on a wide enough terminal.

Motion starts on **full**: plenty of sparks, and a flash on the lanes as
each note starts. `Space` then `*` steps the setting: **off** (the screen
as it always was, nothing flashing — the light choice over SSH, on a
Raspberry Pi, or if flashing bothers you), **calm** (glow and a few
sparks) and back to **full**. What you pick is kept for the next time you
start Phosphor. If you had motion on calm before, it moves to full once
when you update; `Space` then `*` puts calm back.

**The scope.** `Space` then `=` puts the scope where the clip view was:
the mix as it leaves for your speakers. On the left, a vectorscope — a
mono sound stands straight up, a wide one spreads sideways. On the right,
the spectrum from 30 Hz to 16 kHz as a stack of lines, the newest in
front. The top line reads `CORR` (red below zero: that part disappears on
a mono speaker), `WIDTH` and `BAL`. `Esc` closes it, and so do `Space`
`=` again and going to the clip view.

---

## Audio tracks — record a voice, a guitar, a mic

Plug a microphone or a guitar into your audio interface (or use the
computer's own microphone), then:

1. **`Space` then small `a`**, open the **Tracks** family (`h`, down to it, `l`), and
   **`Enter`** on **Audio track · voice, guitar, mic**. The track arrives
   armed, recording **in 1**. The first
   time, macOS asks whether the terminal may use the microphone — say yes.
2. **`R`** records, exactly as it does for notes: the count-in, the loop and
   punching in mid-song all work the same. **`R`** again stops.
3. The recording lands as a clip with its waveform in it. **`Space+P`**
   plays it back.

**Loop passes are takes.** Recording over the loop again and again stacks
each pass on the same clip, the newest on top and playing. Lock the clip
(`h`/`l` to it, `Enter`) and **`[`** / **`]`** pick the take you want;
**`j`** / **`k`** turn the clip down or up a dB at a time; **`e`** opens a
row for each take, to put the best stretch of each together — see
[Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-).
Every take that lands is one `u` — and `u` while still recording throws
the pass you are in away and keeps rolling.

**On the track's header**, `in1` is what it records: `Enter` on it goes
in 1 → in 2 → 1+2 (a stereo pair). **`i`** turns monitoring on and off —
hearing yourself through the track while it is armed. When monitoring is
off the `in1` is crossed out; a laptop's own mic and speakers start with it
off, because they would howl. While the track is armed, the little meter
beside `in1` is the input, and it goes red for a moment if you clip.

**Every armed audio track records**, whichever track you are on — arm two
and record a singer and a guitar at once. A take recorded across two clips
folds them into one comp, their takes kept in its stack, and every bar
the new take did not reach still plays what it played.

**`Space+G` — audio setup** shows the input and output, the input's meters,
how late recordings arrive (measured by itself, every time) and a test
tone (`t`). If takes land a little early or late, `h`/`l` nudges them by a
millisecond (`H`/`L` by ten); the nudge is kept for this computer.

### Choose your input and output (a mic on your interface)

Phosphor starts on the computer's own settings. To record from your audio
interface instead — say a mic in input 1 of a Behringer UMC404HD — pick it:

1. **`Space+G`** opens the audio setup card.
2. **`j`/`k`** to the **input** row and **`Enter`** (or just press **`i`**).
   A list of every device that records opens, each with its inputs and
   rate (`UMC404HD 192k · 4 in · 48k`). **`j`/`k`** to it, **`Enter`**.
3. The card's meters now show the interface: one per input. Sing into
   input 1 and **in 1** moves.

The **output** row (or **`O`**) does the same for what you hear. Both lists
start with **system default**, which follows whatever the computer is set
to. The choice is kept for this computer, not the song. Start Phosphor
with the interface unplugged and it uses the system default and shows the
device red on the card; the choice is kept, so plug it in and pick it again
(or restart) and it is back. Devices are remembered by name, so with two
identical interfaces plugged in, the first one the computer lists is used.
The latency nudge (`h`/`l`) is kept for each input device on its own.

On an interface with four inputs, a track's input picker (`Enter` on `in1`)
goes on past 1+2 to **in3**, **in4** and **3+4**.

**"runs at 44.1k · output 48k"** — Phosphor never changes a device's rate,
because on a Mac that changes it for every app. An input at a different
rate from the output can't be used beside it. If the input's device can
play too, Phosphor asks **use it for both? y/n**: `y` chooses it for the
output as well and uses both the next time Phosphor starts. Or set both
devices to one rate in Audio MIDI Setup.

An output at the rate Phosphor started at switches at once, even while the
song plays. One at another rate is kept and used when Phosphor restarts.

To see what a computer has without starting Phosphor (over SSH, on a
Raspberry Pi): `phosphor --list-devices`.

**The cue (headphones).** `o` on the same card picks where the
playground's cue goes — what you listen to before the room hears it:

- **off** — the default; the speakers play the main mix as always.
- **outputs 3/4** — on an interface with four or more outputs, plug your
  headphones into 3/4; the main stays on 1/2. Takes effect the next time
  Phosphor starts.
- **split** — on a stereo output: the left ear hears the cue, the right
  ear the main mix, both in mono. On an interface with four or more
  outputs, split stays off (it would put the cue in a main speaker) — use
  outputs 3/4 there.

On Linux, outputs 3/4 needs an interface whose own default is four
channels (or a `hw:` device): the shared `default`/PipeWire output mixes
every channel into the speakers, so use split there. If outputs 3/4 will
not open, Phosphor starts on the speakers as usual and says so.

The cue never reaches the main outputs. The choice is kept for this
computer.

- Recordings are 24-bit WAV files in `<song>.samples` beside the song once
  it is saved. Before the first save they wait in a scratch folder and the
  save moves them in; quitting without saving lets them go.
- If the disk can't keep up, the part of a take it lost is silence and the
  bottom bar says how many milliseconds; the rest stays in time.
- Use one interface for both input and output if you can: two separate
  devices run on two clocks that drift apart, which you hear as clicks.
- A recording whose file has gone missing keeps its clip, drawn red and
  silent, and the song says so when it opens.
- The input must run at the same rate as the output; if it does not, the
  track says so instead of recording at the wrong speed.
- Export, solo, mute, effects, sends and the fader all treat an audio track
  like any other: what you hear is what the file gets.
- The loop brace's `y`, `x` and `p` carry recordings too, cut at the brace
  with every take. Pasted recordings replace what they land on — `P` does
  not layer audio.
- A clip starts on its bar wherever a tempo change moves that bar; the
  recording then plays at its own speed — unless you turn its sync on
  (`w`), when it follows the tempo: see
  [Time-stretch](#time-stretch--loops-follow-the-tempo).

## Sample from your browser — record what the computer plays

Heard something in a video or a song you want to sample? Record it
straight onto an audio track — no screen recorder, no editor in between —
then chop it.

1. **`Space` then small `a`**, the **Tracks** family, **Audio track**. It
   arrives armed.
2. On its header, press **`Enter`** on the input cell (`in1`) until it reads
   **`sys`** — the computer's own sound. On a Mac, **`o`** there picks one
   app (Chrome, Safari, Spotify…) or all computer audio. The first time,
   Phosphor asks before it starts (`y`), and then macOS asks to allow
   **Screen Recording** for your terminal: allow it in System Settings ›
   Privacy & Security › Screen Recording, then reopen the terminal.
3. Turn the loop off (**`Space l`**, then **`Enter`**) so it records one long
   take, and press **`R`**.
4. Play the video or the song in your browser. The meter on the track
   moves.
5. Press **`R`** again to stop. The take lands on the track.
6. On the clip, press **`C`**: the chop screen opens on what the clip plays.
   Choose how to cut it, then **`c`** lands the slices on a new sampler track
   under it — one `u` takes it all back, and `Esc` leaves nothing behind.

- Monitoring starts off on `sys`: the computer is already playing the
  sound, and hearing it through Phosphor too would double it.
- On a Mac, Phosphor's own sound is left out. On Windows it records
  everything the output plays, Phosphor included, so stop the song or mute
  the click; on Linux it records the sound server's "Monitor of …" input,
  or where none is listed the default input — set that to a Monitor in
  pavucontrol. Not
  available over SSH or with `--no-audio`.
- Takes land in time like any recording, and a capture at another rate is
  converted to the song's.
- Clear the rights to a sample before you release music with it.

## Import a WAV or MP3 — a sound file on a track (Space+I, `I`)

Bring a drum loop, a vocal, a sample pack's one-shot or a bounce from
another DAW straight onto an audio track.

1. **Put the cursor on an audio track** (or on any track — a new one is
   made for the file) and move the playhead to where it should start.
2. **`Space+I`**, or **`I`** on the tracks pane. The list shows the
   `.wav`, `.mp3` and `.mid` files in the folder; walk to yours (`h` goes
   up a folder, `/` types a path) and press **`Enter`**.
3. Or **drag the file from your file manager onto the terminal window**.
   Drop several and each gets a track of its own.

The bottom bar shows how far it has got (`importing vox.mp3 · reading
43% · esc stops`); **`Esc`** stops it and nothing is added. The song keeps
playing while it reads.

**Where it lands.** On the grid line at or before the playhead (exactly
at it with snap off). On the audio track you are on, if nothing is already
there; otherwise on a new audio track just below, named after the file.
An import never cuts or covers a clip you already have.

**Loops follow the tempo.** Only what is plainly a loop comes in synced,
so it plays in time with your song at its tempo, and the bar says what it
heard: `imported break · 2 bars at 92, synced · w`.

- A file that says its tempo in its name, like `break_92bpm.wav`, follows
  the tempo: by `beats` if it is a beat, by `smooth` (which keeps a held
  sound whole) if it is chords, a pad or a voice.
- A beat that is a whole number of bars long follows by `beats`.
- Anything else plays as it is, for as long as it lasts — an eight-second
  pad is never sliced just because it happens to be four bars at 120.
  `w` on the clip syncs it later, from the tempo it heard.

Your song's tempo is never changed.

**It's a clip like any other.** Move it, trim it, copy it with `y`/`p`, cut
it with the razor, turn it up or down with `j`/`k` on the locked clip.
One `u` takes the whole import back — the new track too — and `Ctrl+R`
puts it back.

- **Your file is never changed.** The song keeps its own copy in
  `<song>.samples` beside it (before the first save, in a scratch folder
  the save moves it out of), so the project opens anywhere.
- A file at another sample rate than the song's is converted once, with
  a high-quality filter, as it comes in. Mono stays mono; a file with more
  than two channels keeps its first two.
- WAV (16-, 24- or 32-bit, any rate) and MP3 import. FLAC, AIFF and OGG
  can't be read yet — save them as WAV first. A WAV that is cut short
  (a crash, a copy that did not finish) brings in what is there, and the
  bar says the file was cut short.
- Up to an hour per file at 48 kHz: the sound is held in memory while you
  work, as a recording is. A longer file is refused before it is read
  (`longer than an hour at 48k · split it first`), and a converted file
  never needs room for two copies of itself.
- If the song's copy goes missing, the clip keeps its place, drawn red and
  silent, and the song says so when it opens.
- An export plays it exactly as you hear it, and so does a bounce. (An
  audio track has nothing to freeze: it already plays audio.)

## Fades and crossfades — smooth edges on audio clips (`f`)

Fade a vocal in, let a drum loop die away, or blend one take into the next.

1. **Lock the audio clip:** on its track, `h`/`l` to the clip, `Enter`.
2. **`f`** opens the fades mode (`-- FADES --` at the bottom left).
3. **`l`** makes the fade-in longer, a grid step a press, and `h` shorter.
   **`H`** makes the fade-out longer and `L` shorter.
4. **`j`/`k`** change the shape of the fade you last moved: linear,
   equal power, log (rises early), exp (rises late), S-curve.
5. **`Esc`** when you are done. The clip stays locked; one `u` takes back
   everything you did in the mode.

`Backspace` clears the fade you are on. `F` on a locked clip is the quick
way: it fades to the playhead from whichever end is nearer. With snap off
(`#`), the keys move a fade by a column. The bottom bar says each fade in
bars and beats (`1¾ beats`, `2 bars ½ beat`) and in milliseconds or
seconds.

**With the mouse,** lock the clip (`Enter`), then drag its top corner
sideways. Once a fade is there, its handle stays on the top cell where the
fade ends, locked or not. A clip without fades still moves by any cell,
corners included, as it always has.

**Crossfades.** Where one clip ends exactly where the next starts, press
`x` in the fades mode (on the end that meets the other clip). The two
sounds blend over a beat, centred on the join; `H`/`L` (or `h`/`l` on the
right clip) and the handle on the join make it longer or shorter. A
crossfade plays a little of the sound each clip hides past its edge, so
the clips need some: trim the clip first if it says `no audio past the
edges`. It grows only as far as that hidden audio reaches (sixteen beats
at most); there it stops and says `longest fade`. The two halves of one recording cut with the razor already join
seamlessly and need none. Pull the clips apart and the crossfade becomes a
plain fade-in.

**Which shape?** For two different sounds, keep **equal power**: the level
stays even all the way through. For one recording cut in two, use
**linear**: equal power would make it 3 dB louder in the middle.

- Fades move, copy and paste with their clip. Trimming an edge keeps its
  fade. Cutting a clip with the razor keeps each fade on its own end.
- Several clips selected? A fade set on one is set on all of them.
- A clip with no fade of yours still gets a tiny anti-click fade at each
  edge, as it always has. Old songs play exactly as before.
- Export and freeze play the fades exactly as you hear them.

## Comping and punching in — the best of every take (`e`, Space `|`)

Sing the verse four times, then keep the best line of each. Or fix one
bar of a good take without singing the rest again.

### Comping

1. **Record a few passes.** On an audio track, put the loop brace round
   the part (`Space` then small `l`) and press **`R`**. Every pass round the loop is a
   take, stacked on the clip; `R` stops.
2. **Lock the clip** (`h`/`l` to it, `Enter`) and press **`e`**. A row for
   each take opens under the track, the newest on top (`-- TAKES --`). Each
   row shows its take's waveform; where the comp plays that take, it is
   lit. The track's own row is the comp — what you hear.
3. **Pick a take** with `j`/`k`, walk to where a good line starts with
   `h`/`l` (a grid step; `H`/`L` a bar), press **`Enter`**, walk to where
   it ends, and press **`Enter`** again. That take now plays there
   (`-- SWIPE --` while you choose; `Esc` calls it off).
4. **`Esc`** (or `e`) closes the rows. The clip stays as you comped it.

With the mouse, **drag across a take's row**: it plays where you dragged.
Click a take's name to make it play the whole comp, and right-click a
take for its menu.

| Key | In the take rows |
|---|---|
| `j` / `k` | The take below / above |
| `h` / `l`, `H` / `L` | Walk a grid step, a bar |
| `Enter` … `Enter` | Swipe: from here to there, this take plays |
| `t` | This take plays over the loop brace (`t` for take: `p` pastes, as everywhere) |
| `w`, `[` / `]` | This take plays the whole comp; the next one down / up does |
| `s` | Hear this take alone (`s` again: the comp) |
| `c` | Print the comp: one new take on top, made from the comp (the bar shows how far it has got; `Esc` cancels) |
| `d` | Delete this take (asks) |
| `Esc` | Close |

**Where two takes meet** there is a short crossfade (10 ms, equal power,
centred on the seam), so the switch never clicks. Two stretches of the
same take next to each other join into one — never crossfaded with
itself. To shape a seam yourself, use `f` on the clip after it (see
[Fades and crossfades](#fades-and-crossfades--smooth-edges-on-audio-clips-f)).
With snap off (`#`), swipe edges move a column at a time, which helps
when a grid line would clip a breath.

**Nothing is lost.** Every take stays on the clip until you delete it
(`d` asks), and every take is saved with the song. Each swipe, print and
delete is one `u`. Printing (`c`) renders the comp, crossfades and all,
into a new take on top — the old takes stay under it, so you can still go
back to any of them.

The comp sits on the track as clips side by side, one per stretch. Move,
copy or cut them like any clips; select them all (`H`/`L` on a clip) to
move the whole comp at once. Recording again over a comp: the new take
plays the bars you recorded, the comp stays everywhere else, and `u`
brings the old bars back.

### Punching in — record only inside the brace

1. **Put the loop brace on the bars to fix** (`Space` then small `l`, then `h`/`l` and
   `H`/`L` for its ends).
2. **Turn the punch on:** `Space` then `|`, or `Enter` on the transport's
   **`punch`** cell (after `rec`). Each press steps it: `punch:1` (a bar of
   pre-roll), `punch:2`, `punch:0` (none), off — on a bar short of room it
   reads `P1`, `P2`, `P0`. It reads red while on, and
   the brace's edges turn red on the bar numbers.
3. **Press `R`.** The song starts the pre-roll before the brace and plays
   on through; only the brace is recorded (`▶ PUNCH` before it, `● REC`
   inside). `R` stops. A count-in, if you set one, clicks first.

With the loop on, the punch records a take on every pass round the brace —
loop it a few times, then comp. `R` while the song plays records once the
playhead reaches the brace. The record switch (`Space+r`) and play obey the
punch too.

**On an audio track** you hear the old take up to the punch-in and your
input inside the brace (with monitoring on), then the old take again. The
new take keeps a bar of sound past each edge, and lands crossfaded into
the old take at both ends — the old take is still there, as a take of the
comp. Press `e` on the clip to move the edges.

**On an instrument track**, `take:dub` (the transport's `take` cell)
layers the new notes in the brace; `take:new` clears only the notes inside
the brace before it records. A note held past the punch-out ends there.

- The punch and its pre-roll are saved with the song. Old songs open with
  it off and play exactly as before.
- Export, freeze and bounce play the comp exactly as you hear it.

## MIDI files — bring a song in, send one out

A MIDI file (`.mid`) holds the notes of a song, not its sound. Every DAW
reads and writes them, and the internet is full of them.

**Bring one in — `Space+I`.** A list of the `.mid` files in your projects
folder opens, with the audio files beside them (see
[Import a WAV or MP3](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i);
`/` types a path instead). Pick one and press `Enter`:

- Each part of the file becomes a track, with one clip holding its notes,
  mod wheel, pitch bend and pressure (the channel's, and each key's on
  its note).
- Each track gets the nearest sound Phosphor has: a piano on the DX7, strings
  on the Juno, an electric piano on the Rhodes, and so on. Drums (channel 10) go on a
  Drum Rack, on the kit the file asks for. A part with no sound named plays
  the Phosphor Synth. Change any of them as usual afterwards.
- The music goes in at the bar the playhead is on, after your other tracks.
- **Into an empty song**, the file brings its tempo and time signatures.
  **Into a song with music in it**, your tempo stays, and the bottom bar
  says what the file's was ("kept your 120 bpm · the file's was 96").
- One `u` takes the whole import back out — every track, and the tempo if
  it came in. `Ctrl+R` puts it back.

**Open one as a new song — `Space+O`.** The open list shows `.mid` files
beside your projects. `Enter` on one closes the current song and opens the
file as a new one — 120 BPM and 4/4 unless the file says otherwise, the
loop brace off. It has no project file yet: `Ctrl+S` offers the `.mid`'s
name for one, so the `.mid` itself is never written over. If the song you
had open has changes you have not saved, `Space+O` asks first
(`Unsaved changes — open anyway?  y/n`), whatever you are opening.

**Send one out — `Space` then small `b`, format `midi`.** Set the `format` row to
**midi** and press `Enter` on `▶ export`. You get a standard (type 1) MIDI
file another DAW can open: a named track per instrument, the tempo and time
signatures, and the notes, mod, bend and pressure exactly as they play —
the whole song or just the loop brace — a note held into the brace starts
at its first tick, and the mod wheel and bend come in at the values they
had there. As with audio, muted tracks are left out and a solo is
honoured; audio tracks are sound, not notes, so they are left out too and
the card says so. Running patterns are written as notes. A
**stopped** pattern, or a track whose MIDI effects (arp, chords) change
what it plays, is named on the result card rather than quietly left out —
print the effect into the clip first (`c` on the effect chain) if you want
its notes. Without the screen: `phosphor --export song.phos song.mid`.

---

## Tempo changes and time signatures — the ruler

The ruler is your song's timeline. Press **`Space+T`** and four rows open
above the tracks:

| Row | What it's for |
|---|---|
| **sections** | Name the parts of your song: intro, verse, chorus. See [Sections](#sections). |
| **tempo** | How fast the song plays, and where it speeds up or slows down. |
| **time sig** | How many beats are in a bar (4/4, 3/4, 6/8), and where that changes. |
| **chords** | The song's chords. Tracks that **follow** them play in those chords. See [Chord track](#chord-track--chords-the-other-tracks-can-follow). |

A row with nothing on it yet tells you what it's for and which key starts it.

**The one rule: bar 1 is the whole song.** The tempo and time sig at bar 1
are the song's own. Change them there and the whole song changes. To change
the tempo partway through, move to a later bar first and type it there. From
that bar on the song plays at the new tempo, and every bar before it stays
as it was. Every change tells you which bars it reached:

- at bar 1: `song tempo now 140 · every bar`
- at bar 9: `tempo 140 from bar 9 · bars 1–8 stay 120`
- a time sig at bar 5: `3/4 from bar 5 · bars 1–4 stay 4/4`

The cursor opens on the tempo row, at the bar the playhead is on. The
cursor's row shows its bar (`bar 9`), and a shaded column runs down every
row to the bar numbers, so you can see where `a` will land. The top bar
always shows the tempo and time sig where the playhead is (`bpm:128  7/8`).
After a time sig change, the bars after it redraw at their new width and
renumber.

- **`h`/`l`** move along by bars, **`j`/`k`** change row. It always opens on
  the tempo row, so `k` is always the sections row and `j` `j` the chords.
- **`a`** types a value at the cursor: a tempo (`128`, or `92.5`) on the
  tempo row, a time sig on the time sig row. A time sig can be typed `3/4`,
  `3 4`, `3-4` or `3:4`, and a lone `3` keeps the note value you're in (`3`
  in 6/8 is 3/8). If you type a time sig on the tempo row, it goes on the time
  sig row for you. The box's title says whose value it is: `song tempo ·
  from bar 1`, or `tempo from bar 9`. On a change that is already there,
  `a` gives it a new value. Anything it can't read is refused in words that
  say how to type it, and nothing changes.
- **`f`** on the chords row makes the track you're on follow the chords
  (press again for the next way of following). See [Chord track](#chord-track--chords-the-other-tracks-can-follow).
- **The mouse:** click a row to put the cursor there (click a row's name on
  the left to pick that row and stay on the same bar). Double-click to type a
  value there (the same as `a`). Right-click for that row's menu. Clicking the
  bar numbers moves the cursor to that bar.
- **`d`** deletes the change under the cursor — it asks first. Bar 1 always
  has a tempo and a signature; `a` changes them.
- **`Enter`** picks a change up; `h`/`l` carry it, and `Enter` puts it
  down. A change cannot pass another one.
- **`r`** turns the tempo from the change before the cursor into a smooth
  **ramp** up (or down) to the next change. `r` again makes it a jump.
- **`g`** lets the tempo cursor move by beats, for a change in the middle
  of a bar. Signatures always sit on bar lines.
- **`y`** copies the change under the cursor — or, with the loop brace on
  and no change there, every change on that row inside the brace — and
  **`p`** pastes at the cursor, keeping the spacing. Pasting over a change
  asks first.
- **`+`/`-`** change the tempo under the playhead, from anywhere, and say
  which one moved: `tempo at bar 17: 128`.
- **`u`** undoes any of it; **`Esc`** closes the ruler.

What happens to the music: notes stay on their beats, so a faster bar
plays its notes sooner — the grid never moves. After a new signature the
bars renumber. The metronome clicks the signature: every beat in 3/4 or
4/4, the groups in eighth-note signatures (6/8 in two, 7/8 as 2+2+3).
Delay sync, the arpeggiator and the step sequencer follow the tempo as it
changes, and an export plays the changes exactly as you hear them.

If a signature earlier in the song changes so a later one no longer falls
on a bar line, the bar before it is cut short and the later signature
starts a fresh bar — nothing moves, and the ruler tells you which bar.

The changes are saved with the song. A song without any opens exactly as
it always did.

---

## Time-stretch — loops follow the tempo

Put a drum loop on a sampler pad and it plays in time with your song,
whatever tempo the song is at. Change the tempo and the loop follows.

**Loading a loop.** Press `a` on a pad and pick `loop 100bpm.wav`. The
sampler works out the tempo the loop was made at — from the number beside
"bpm" in the file name, or else from its length (a whole number of bars
between 70 and 180 bpm, the one nearest your song's tempo) — and the flash
says so, and how it knew: `100 bpm (name) · beats`. A kick, a crash or anything else
that is not a loop is left alone.

**The two controls** are at the bottom of the sound's controls on the
panel (`j`/`k` to reach them, `Enter` to hold one, `Esc` to let go):

- **`sync`** — how the sound follows the tempo. `h`/`l` step through:
  - `off` — plays at its own speed, as a sampler always has;
  - `beats` — cut at each hit, every hit played at its own speed and moved
    to where the new tempo puts it. Best for drums. A loop starts here.
  - `smooth` — stretched with the pitch kept. Best for pads, chords and
    voices.
  - `repitch` — faster is higher and slower is lower, like a record.
- **`bpm`** — the tempo the loop was made at. `h`/`l` move it by 1,
  `H`/`L` halve or double it (the usual mistake: a 170 loop read as 85).
  Type a number to set it exactly — press a digit while it is held, type
  `92.5`, `Enter`.

While a loop is being stretched to a new tempo a `…` shows beside its
sync, and you keep hearing it as it was. The new version takes over at the
next hit of the pad, usually well under a second later.

**Audio clips** on an audio track have the same two settings. A recording
starts with sync off — it was played to the song — but you can turn it on
to make it follow later tempo changes: lock the clip (or open its view)
and press **`w`** to step sync round — beats, smooth, repitch, off (`W`
the other way) — **`<`**/**`>`** to move its
tempo by 1, **`{`**/**`}`** to halve or double it, or a digit to type it.
A synced recording follows every tempo change in the song exactly, ramps
included.

Good to know:

- A pad follows the song's first tempo. An audio clip follows every change.
- `tune` and keytrack still change a sound's speed, as on any hardware
  sampler; sync only fixes its length to the tempo.
- Chopping a synced loop gives slices that follow the tempo too, and the
  replay clip lines up with your bars.
- Every change is undone with `u`, and copying a sound copies its sync.
- The song file keeps each sound's sync and tempo; the stretched audio is
  made again when the song opens, never saved. An export plays exactly
  what you hear.

---

## Arranging — sections, groups, freeze

Three tools for shaping a whole song.

### Sections

Name the parts of your song — intro, verse, chorus — on the ruler, then
move them around with everything in them.

1. **`Space+T`** opens the ruler; **`k`** goes up to the **sections** row.
2. Walk to a bar with **`h`/`l`** and press **`a`**. It offers a name
   (intro, verse, chorus, bridge, outro, then "section 6"…): `Enter` takes
   it, or type your own. A section runs until the next one starts.
3. Now, with the cursor in a section:
   - **`J`** swaps it with the next section, **`K`** with the one before.
     Its notes, tempo changes, signatures, chords and name all move together, and
     the other section closes up behind it. One `u` puts it back.
   - **`Enter`** puts the loop brace round it and turns the loop on, so
     you hear it go round — and the loop editor's `y`/`x`/`p` work on it.
   - **`y`** copies it with its music; walk to another bar and **`p`**
     stamps the copy there, replacing what was there (it asks first). A
     stamp past the song's end mark moves the mark to its end.
   - **`n`** renames it, **`d`** deletes its start (it asks; the bars join
     the section before).
   - **`e`** marks the end of the song on this bar. Exports, freezes and
     the loop editor's whole-song brace stop there. `e` on the same bar
     takes the mark away.

Section names show along the top of the lanes, and the top bar names the
section the playhead is in — "verse 2" when there are two verses. Every
"chorus" gets the same colour.

**Jump to a section:** press **`'`** and then a number — `'2` goes to the
second section, `'0` to the tenth. It works from any pane (not while you are
typing a name or a search, where `'` is just a letter). While the song plays it waits for the next bar line so it
stays in time, and the top bar shows `→ chorus at bar 9` until it happens;
`Esc` changes your mind. When the song is stopped it goes there at once,
even outside the loop brace — play starts there and the loop takes over
when it gets to it; while playing with the loop on, a section outside the
loop is refused (turn the loop off to go there).

### Groups

Put several tracks under one fader — drums, say, or all the backing vocals.

- In the tracks pane, hold **Shift** and press **`J`** or **`K`** to
  select a run of tracks (or just stand on one).
- **`g`** makes a group above them. The group has its own fader, mute,
  solo, pan, sends and effects, and everything in it plays through it.
  Its fader starts at 0 dB, so grouping changes nothing until you move it.
  Its fader, pan and sends hold with `Enter` and drag like any track's.
- **`f`** folds the group's tracks out of sight (and back).
- **`G`** ungroups: the group goes, the tracks stay. If the group had
  effects on it, it asks first.

Muting the group mutes everything in it; soloing the group keeps its
tracks; soloing one track keeps its group. A group, like a send bus, holds
no clips and is never armed — its tracks do the recording. The tracks still send to the
reverb and delay themselves. Groups are saved with the song, undo with
`u`, and an export plays them exactly as you hear them.

### Freeze

A heavy instrument with heavy effects can be turned into plain audio to
give your computer a rest.

- Save the song first (the audio is kept beside it), then stand on the
  track in the tracks pane and press **`F`**. The bottom bar shows how far
  it has got; `Esc` on that track's row asks whether to stop it (anywhere
  else `Esc` does what it always does).
- The track now plays its own sound, rendered: its instrument and effects
  are switched off, and the row says **`frz`**. Its fader, pan, mute, solo
  and sends still work.
- Trying to change its notes, its sounds or its effects asks
  "unfreeze it to edit? y/n" — moving the cursor around it does not.
  **`F`** again, or `u`, unfreezes it. A frozen track can't be armed or
  recorded on, and moving a section or cutting the loop brace over its
  notes is refused until it is unfrozen (it says which track). A
  compressor keyed from a frozen track hears its own track until the
  frozen one is unfrozen, and a frozen kit's pads can't be picked as a
  sidechain source.
- Notes left to [chance](#chance--notes-that-sometimes-play) are frozen as
  they play the first time through, so a frozen track plays the same notes
  every time round the loop.

The audio lives in `<song>.samples/freeze/`. If that file goes missing,
or you change the song's tempo after freezing, the track plays live
again, shows `frz` in red, and says so — press `F` to freeze it again.

### Bounce — a track to audio

When a part is finished, print it to audio: stand on the track in the
tracks pane and press **`b`** (or `Enter` on **bounce** in the `Space`
menu). Save the song
first — the audio is kept beside it.

- A new audio track appears right under it, called `Bass-au` after
  `Bass`, playing what the track played: its instrument, MIDI effects and
  effects are in the sound. It takes over the track's fader, pan, sends,
  EQ, group and the lanes that ride them, so the mix sounds the same.
- The original is **muted**, not removed — unmute it to change the part
  and bounce again. `u` takes the audio track away and unmutes it in one
  step.
- Each clip becomes an audio clip in the same place, ringing on until its
  sound dies away (at most 10 seconds) or the next clip starts. Clips that
  touch become one.
- Only some clips: stand on a clip (and widen with `H`/`L`) before `b`.
- **`B`** bounces **in place**: it asks `Replace 'Bass' with its audio?
  y/n` and the track becomes the audio track. `u` brings the instrument
  back.
- A frozen track bounces its frozen audio as it is, without rendering.
- The bottom bar shows how far it has got; `Esc` on the track's row asks
  whether to stop, and nothing changes.
- Like every audio clip, a bounced clip fades in and out over 5 ms at its
  edges, so a cut never clicks.

---

## Chord track — chords the other tracks can follow

Write the song's chords once, on the ruler, and let your parts play along
with them. Change a chord later and every part that follows it changes too.

Chords on their own make no sound and change nothing: they only matter to
a track that **follows** them. The quickest way: on the chords row, press
**`f`** and the track you're on follows (press `f` again for the next way
of following, described below).

**Writing the chords.** Press **`Space+T`**, then **`j`** twice to the
**chords** row.

- **`a`** types a chord at the cursor: `Cm7`, `F#maj9`, `Bb7b9`, `Dsus4`,
  `C/E` (C over E), or `N.C.` for a rest. The usual other spellings work
  too (`CM7`, `C-7`, `CΔ`, `Cø`). A name it can't read is refused in
  words — `can't read 'Hx' · try Cm7 or F#maj9` — and nothing changes.
- **`r`** listens: play the chord on your MIDI keyboard, watch the bottom
  line name it (`hearing Cm7`), press **`Enter`** to put it at the cursor
  (it needs a MIDI keyboard plugged in — without one, `a` types the chord).
- **`P`** opens a list of saved **progressions** — the chord fx's own
  (2-5-1, gospel, backdoor…) and any you saved yourself — with their chords
  in a key you choose (it starts on the root of the chord at the cursor).
  The bar reads `-- PROG --`; `j`/`k` pick one, `h`/`l` change the key,
  `Enter` puts it in a bar a chord from the cursor, `Esc` cancels.
- A chord lasts until the next one. **`Enter`** holds a chord: `h`/`l`
  move it, **`H`/`L`** move where it ends, `Enter` puts it down.
- **`d`** deletes (it asks), **`y`**/**`p`** copy and paste, **`g`** lets
  the cursor stop on beats, **`u`** undoes any of it.

The top bar shows the chord at the playhead. Copying a stretch of song
with the loop brace (`y`, `x`, `p`) brings its chords along.

**Following them.** On a track, walk with `h`/`l` to the cell after the
arm switch (it shows `fol` when the cursor is on it) and press **`Enter`**
to step through:

- **scale** — notes that aren't in the chord's scale move to the nearest
  note that is.
- **chords** — every note moves to the nearest note of the chord.
- **voicing** — notes you strike together are moved onto the chord with
  the least movement: the lowest note of each struck group goes to the
  chord's bass, the rest to the nearest chord notes above it. A note you
  add to a chord you are holding joins it on a chord note it doesn't have
  yet. A single note on its own follows as in chords.

The track header shows `scl`, `chd` or `vce` while a track follows. A note
keeps its pitch until you let it go, so a long pad doesn't re-strike when
the chord changes. Your recordings keep what you actually played; follow
happens as the track plays, live keys included. Drum Racks and a sampler's
pads never follow — their keys are sounds, not notes — and say so.

The piano roll tints the current chord's notes (and, fainter, its scale)
so you can see where the harmony is. To make the followed notes permanent,
press **`c`** on the `[trk fx]` tab: they are printed into the clip and
following turns off — one `u` brings back both. The chord fx's **key**
knob can be set to *chord track*, so its keys play the chords of the
current chord instead of a fixed key.

Exports and renders play the chords exactly as you hear them, and a MIDI
export writes the followed notes. The chords are saved in the song by
name; songs without them open exactly as before.

---

## Chordulator — play chords with your left hand, and your right hand can't miss

Play a chord with your left hand and the chordulator works out what it is.
Every note your right hand plays then moves to the nearest note that fits
that chord, so nothing you play clashes.

1. Select an instrument track, open `[trk fx]` and press **`a`**. Pick
   **`chordulator · midi`**.
2. Play a chord below the split (**C4**). The panel names it, for example
   `Am7`, and lights its keys. The lowest note you hold is the bass, so C
   with E lowest reads `C/E`.
3. Play a melody above the split. Each note moves to the nearest note that
   fits the chord. A tie goes down, and how hard you play is kept.
4. Let go of the chord and it stays, so your left hand is free. The panel
   says `held`.

**What the panel shows.** The chord sits on a keyboard:

- your left-hand keys in the track's colour, and the chord's other notes
  (ones you didn't play) a shade darker;
- the notes your right hand actually sounds, after fitting, in the accent
  colour, and a key you pressed that the fit moved in a dimmer shade of it;
- a dot under every key you're holding: filled when it sounds as you
  played it, hollow when the fit moved it;
- the split, marked over the keys.

Beside the keys, **how it fits** lists the notes the right hand is fitted
to (the chord's scale, or its own notes) and shows what you played next to
what it became, for example `you played B4 D5` and `it sounds C5 D#5`.
If the song has a [chord track](#chord-track--chords-the-other-tracks-can-follow),
a row under the keys shows its chords for the section you're in, with the
current one lit. On a small screen the keyboard gets smaller and the knobs
stay.

The knobs (`Enter` on the chordulator row, then `j`/`k` and `h`/`l`):

- **split** — where the left hand ends. Default C4.
- **fit** — **scale** (the default) keeps notes from the chord's scale, so
  passing notes still work. Am7 uses A dorian. **chords** uses only the
  chord's own notes.
- **left** — **sounds** plays your left-hand chord as well. **silent** only
  names the chord and plays nothing.
- **hold** — **on** keeps the chord after you let go. **off** drops it when
  your hand comes up, and then the right hand plays as it is.

One key on its own is a major chord. Two keys a third apart (or a sixth) make
the chord they belong to: C and E is C, A and C is Am. A shape with no chord
name is used as it is, and the panel lists its notes.

A right-hand note keeps its pitch until you let it go, so a long note doesn't
move when the chord changes. If you strike both hands together, the right
hand fits the new chord even when it lands a moment first. No note is ever
delayed.

Recordings keep exactly what both hands played, and the chordulator fits
them again as the song plays. Change a left-hand note in the piano roll and
the melody over it follows. Press **`c`** on `[trk fx]` to print the fitted
notes into the clip for good. Exports and freezes sound exactly like
playback.

`y` on the chordulator copies it with its settings. `p` on another track's
`[trk fx]` pastes it there, and it asks before replacing one that is already
there. The rack holds a chord device, a chordulator, a Tonnetz and an arp,
always in that order, and a [wingman](#wingman-see-another-tracks-keys-while-you-play)
after them, which plays nothing. The chord device can feed the chordulator: one finger makes a
voicing, and your right hand fits to it.

The chordulator only goes on instruments that play pitches. A Drum Rack or
a sampler in pad mode says so and doesn't add it. While a chordulator is on
a track, that track's chord-track follow stands aside, so notes are never
fitted twice.

---

## Tonnetz — walk from chord to chord, one key a move

A Tonnetz is a map of notes laid out so that every triangle on it is a
chord: fifths run across, thirds run up the slopes, and the triangles that
share a side share two notes. Moving to a neighbour changes one note by a
step, so every move sounds smooth, and the Tonnetz effect lets you walk
that map from your keyboard or a pad controller.

1. Select an instrument track, open `[trk fx]`, press **`a`** and pick
   **`tonnetz · midi`**.
2. Play a key in the **C2** octave to start somewhere: one key is its
   major chord, a key with the minor third above it is the minor one.
3. Play keys from **C3** up. Each key is a move, not a note: the chord
   goes somewhere new and sounds while you hold the key. The notes the two
   chords share keep ringing; only the voices that move play again.

The **mode** knob picks how the keys are read: **layers** (the whole
keyboard, the default), **simple** (one octave of moves, repeated),
**pads** (a pad grid) or **grid** (every key a chord of its own). Songs
made before the layers came open in simple and play exactly as they did.

### Layers: every octave a different job

Each octave of the keyboard does one kind of thing, and inside every
octave the keys read the same way left to right, so once you know one
octave you know the pattern of them all:

| keys | layer | what a key does |
|---|---|---|
| A0 – B1 | bass | puts that note under the chord while you hold it (C/E, F/A …). On its own it plays the bass note. Hold two and the newest sounds; let it go and the other comes back |
| C2 – B2 | start | picks a chord to jump to |
| C3 – B3 | moves | the single moves (the table below) |
| C4 – B4 | two-step | the 12 chords the single moves can't reach, so the two octaves cover all 24 |
| C5 – B5 | named | moves with names, counted from the chord: C# the tritone sub, D the V of V, Eb E Ab A the chromatic mediants, F the borrowed iv, G the V7, Bb the backdoor bVII7, C home, F# and B a step round the octatonic and hexatonic cycles |
| C6 – B6 | colour | the single moves again, landing with colour: maj7/m7, add9, sus2, sus4, and G lands on the dominant 7 |
| C7 – C8 | voicing | C/D an octave down/up, C#/D# the inversion below/above, E closer, F wider, F# the next bass, G the chord knob's colour off/on (sevenths on/off when the knob is on triad), G# latch on/off, A back to the chord before, Bb again, B home, C8 everything off |

The voicing keys change how the chord sounds, not your knobs. They reset
when you press play or go home.

On a keyboard with fewer than 88 keys, use its octave buttons to reach
the other layers. The ribbon under the map lights the layer of moves you
last played, so you always know which one the map is showing.

The single moves are the same in every layer that uses them. From C
major, most keys land on the chord with their own name:

| key | move | from C | from Am |
|---|---|---|---|
| C | play the chord again | C | Am |
| C# | slide (S) | C#m | Ab |
| D | major ⇄ minor (P) | Cm | A |
| Eb | up a minor 3rd | Eb | Cm |
| E | L | Em | F |
| F | down a 5th | F | Dm |
| F# | down a minor 3rd | A | F#m |
| G | up a 5th | G | Em |
| Ab | down a major 3rd | Ab | Fm |
| A | relative (R) | Am | C |
| Bb | up a major 3rd | E | C#m |
| B | N | Fm | E |

D, E and A flip the chord between major and minor across one side of its
triangle, and pressing the same one again comes back. The black keys pair
up as mirrors: Eb and F# go a minor third each way, Ab and Bb a major
third.

**Simple.** The first layout, kept for anyone who likes it: keys below
the split (**C4**) pick the chord and every octave above it plays the
single moves.

### Why does the same key give a different chord?

Most Tonnetz keys don't name a chord. They name a move, like "up a
fifth" or "flip to the relative minor", taken from wherever you are now.
The **repeat** knob says what pressing the same key again does:

- **stay** (new Tonnetz devices): the same key plays the chord it took
  you to again, the same notes. Only a different key moves on. In simple,
  every octave above the split is the same key, so G4 after G3 replays.
- **walk**: the same key moves again, so G G G walks round the circle of
  fifths. Songs made before the knob open on walk and sound as they did.

Back (A7) and the cycle keys (F#5, B5) go further each time in both,
because that's their job. Each chord is led smoothly from the one before,
so a chord you reach by another road may sit a few notes higher or lower;
it's still the same chord. Play, a loop coming round and **`g`** start
again from the start chord. On the pads with **stay**, a pad you strike
after letting go of every pad is always the same note. If you want every
key to always play one fixed chord, use **grid**.

Keys struck in the start octave (C2, or under the split in simple) within
30 ms of the first, while it's still down, count as one chord. When you
press one start key, its root and fifth sound at once, and the third
follows within 30 ms unless a second key names the chord (add the minor
third for minor). So a minor chord you roll in never flashes a major
third first; a major chord from a single key just rolls very slightly. A
key struck again always counts as a new press, however fast you play it,
and your sound card's buffer size never changes what you hear.

### Pads: the map under your fingers

With **mode** on **pads**, each pad of a grid controller is a note of the
map: fifths run to the right and major thirds run up. Any three pads that
all touch make a chord, and every chord has the same shape in every key:

- a pad, the pad to its right and the pad above it — **major** (an L);
- a pad, the pad to its right and the pad below that one — **minor**.

Hold one pad for a note, two for an interval, three for a chord, a fourth
for a seventh. The notes are voiced in the low/high range and led from
the last chord, so moving one finger moves one voice. With **repeat** on
**stay**, the first pad you strike with every pad up sounds in the octave
from middle C, so a pad on its own is always the same note.

Tell the Tonnetz which pad is which with the **pads** knob: **lpad** for
a Launchpad in Programmer mode (switch it to Programmer mode first, from
its settings), or **4×4**, **4×8** and **8×8** for grids whose rows count
up from the **first** note (MPK, Maschine, Push's user mode, the Deck).
Or press **`r`** on the panel and hit the bottom-left pad, then the one
above it: the Tonnetz sets both knobs for you, and **`u`** undoes it.

The bottom-left pad plays the start chord's root. The Launchpad's arrow
buttons scroll the grid around the map; play and home put it back. The
map wraps round, so on an 8×8 every chord is already there somewhere, and
scrolling only moves it under your hand. On a 4×4 it changes what you can
reach. Notes from keys that aren't pads play as themselves.

### Grid: every key is a chord

With **mode** on **grid**, every key plays one chord, always the same
one. The key's name isn't the chord's: C4 plays Gm, and F4 plays the start
chord. Each octave of the keyboard is one row of the map: twelve chords,
major and minor in turn, and any two keys side by side share two notes,
so sliding along the keys sounds smooth — except from B to the next C,
where you step onto the next row. The octave above is the row
above on the map, a major third up, so the same key one octave up plays a
different chord, and three octaves up you're back where you started. All
24 major and minor chords are on the keyboard, most of them more than
once, in different registers.

The **start** knob picks the key chord, and **F4** plays it. With start on
C:

| octaves | C | C# | D | D# | E | **F** | F# | G | G# | A | A# | B |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C1, C4, C7 | Gm | Bb | Dm | F | Am | **C** | Em | G | Bm | D | F#m | A |
| C2, C5 | Bm | D | F#m | A | C#m | **E** | G#m | B | D#m | F# | A#m | C# |
| C3, C6 | D#m | F# | A#m | C# | Fm | **Ab** | Cm | Eb | Gm | Bb | Dm | F |

The six chords of C major (Dm F Am C Em G) sit together on D4 to G4, with
the flat side's chords below them and the sharp side's above. Turn
**start** to move the whole map, or play a chord and press **`G`** to make
it the key chord.

The chord sounds in the octave of the key you play, so C1's keys sound
low and C7's high; the low and high knobs aren't used here. The **keys**
knob says what happens when you hold more than one key:

- **one** (the default): the newest key's chord plays. While your keys
  overlap, the new chord moves as few notes as it can from the last, and
  the notes they share keep ringing. Let go of it and the chord of the key
  you're still holding comes back, like a mono synth. A chord struck on its
  own plays with its root at the bottom. **latch** keeps the last chord
  ringing, and the chords you play after it move smoothly from it.
- **stack**: every key you hold plays its own chord at once, so you can
  layer two or three chords. A note two chords share plays once, at the
  loudness of the key that started it, and letting go of one key never
  stops a note another key still needs. The computer keyboard plays one
  key at a time, so try stack from a MIDI keyboard, or hold a triangle
  with the mouse and play a key.

**chord**, **bass** and **voicing** work as in the other modes, except that
nothing is voiced below C1 from the C1 octave up, and a bass note that
would fall under C1 is left out rather than rumbling. At the top, nothing
sounds above C8: a chord on the highest keys drops the notes that would
pass it an octave, keeping every note of the chord. Pressing
play, a loop coming round or a clip starting stops a latched chord if no
key is down, so a clip of grid chords plays the same from anywhere.

**What the panel shows.** The map itself, with your chord lit in the
middle and its three notes marked. Every triangle a key of the layer you're
on can reach is labelled with that key and its move, so you can see where
each key will take you. The two-step and named layers reach further, so
the map zooms out for them. A line runs back through the last few chords
you walked, and `◆` marks the start chord. Beside the map: the chord in
big letters, what it is counted from the start chord (`bVI of C`), the
move you just made, the path so far, and the notes on a small keyboard,
the ones that moved brightest. Under the map, the layer ribbon, then the
twelve keys of the layer you're on, each with its move and the chord it
plays from here; on **stay** the key you just played reads `↻` (or
`again` where there's room). The title says the repeat setting and which
keys name a chord and which move from where you are. On the pads, the map is your grid, note for note, with
the pads you hold lit and the chord they make named; the triangles one
finger away are tinted, named where there's room. Under everything, a
keyboard the width of the panel lights the exact notes sounding and names
each under its key, with the chord's name above, so a chord you find on
the pads you can learn on a keyboard. On the grid, the map
is your keyboard: one row an octave, named at the left, every triangle
showing its chord and its key, the keys you play lit with their notes.
Under it, a strip of the octaves (each with the chord its F plays) and the
twelve keys of the octave you last played, each with its chord and what
that chord is in the key. A small panel shows the rows around the one you
last played, and one too narrow for the triangles lists that octave's
twelve keys and their chords instead. Click a triangle to play its chord; drag across triangles to
walk with the mouse.

The knobs (`Enter` on the tonnetz row, then `j`/`k` and `h`/`l`). A knob
the mode doesn't use is drawn dim:

- **mode** — **layers**, **simple**, **pads** or **grid**.
- **split** — simple only: where the start keys end and the move keys
  begin. Default C4.
- **start** — the chord the walk starts from; on the grid, the key chord
  that F4 plays. Default C.
- **low** / **high** — the range the chords are voiced in. Default F3 to F5;
  keep at least an octave and a half between them. Not used on the grid.
- **voicing** — **close** or **drop2** (wider).
- **bass** — **off**, **root** (the chord's root under the range) or
  **lowest** (the lowest voice an octave down, so you hear inversions).
- **chord** — the colour every chord plays in (see below). Default
  **triad**.
- **latch** — **on** keeps the chord ringing after you let go, until the
  next key moves it. Not used with keys on stack.
- **trail** — how many past chords the map draws.
- **pads** / **first** — pads only: the grid's layout and its bottom-left
  note.
- **keys** — grid only: **one** chord at a time, or **stack** every key you
  hold.
- **repeat** — what pressing the same key again does: **stay** plays the
  same chord again, **walk** moves on again (see below). New Tonnetz
  devices stay; songs made before the knob open on walk. Not used on the
  grid.

Panel keys: **`g`** goes back to the start chord, **`G`** makes the chord
you're on the start chord, **`x`** stops a latched chord, **`r`** learns a
pad grid.

### The chord knob: sevenths, ninths and more

The walk moves between major and minor chords. The **chord** knob turns
every one of them into a bigger chord on the same root, so the same moves
play lusher harmony. Turn it while you hold a chord and it changes at
once; the notes the two share keep ringing.

| chord | on C | on Am |
|---|---|---|
| **triad** | C | Am |
| **7th** | Cmaj7 | Am7 |
| **in key** | the 7th each chord has in the start key (below) | |
| **9th** | Cmaj9 | Am9 |
| **11th** | Cmaj9#11 | Am11 |
| **13th** | Cmaj13 | Am13 |
| **6th** | C6 | Am6 |
| **add9** | Cadd9 | Amadd9 |
| **dom7** | C7 | A7 |
| **sus2** / **sus4** | Csus2 / Csus4 | Asus2 / Asus4 |
| **dim** / **dim7** | C° / C°7 | A° / A°7 |
| **ø7** | Cø7 | Aø7 |
| **aug** | C+ | A+ |

**in key** gives every minor chord its m7, and a major chord a dominant 7
when the start key holds its flat seventh, a maj7 when it doesn't. With
start on C: Cmaj7 Dm7 Em7 Fmaj7 G7 Am7. Chords from outside the key follow
the same rule, so D, E, A and B play as D7, E7, A7 and B7, which lead back
into the key, Ab and Eb as Abmaj7 and Ebmaj7, and Db as Db7. With start on
Am it's Am7 Dm7 Em7 Cmaj7 Fmaj7 G7, and E plays E7.

The 11th on a major chord raises the eleventh (Cmaj9#11), because a
plain eleventh clashes with the third. dom7, sus, dim, ø7 and aug set the
chord's quality themselves, whatever the move left. Keys with a colour of
their own (the colour layer, the named V7 moves) keep it. On the pads, the
knob colours three pads that make a chord; more pads play as you hold
them. Voicing key **G7** turns the colour off and back on.

Big chords are voiced like a pianist would. If one doesn't fit the range
it drops its fifth first, then its root when the bass is playing it, and a
drop2 chord closes up. The third, the seventh and the colour note always
stay. A chord never sounds more than six notes, bass included. Stacking
big chords on the grid uses a lot of voices, so give your synth enough
polyphony.

Songs saved with the old **7ths** knob open with **chord** on **triad**
(7ths off) or **7th** (7ths on) and sound exactly the same.

Every time you press play, every time a loop comes round and every time a
clip begins, the walk starts again at the start chord. So a clip of moves
plays the same chords wherever you play it from, printing it with `c` gives
what you heard, and exports sound exactly like playback. If a chord is
ringing at that moment (a key held, or latch on), it carries on as the
start chord instead of stopping. With the song stopped you can wander as
far as you like.

If a chord device or a chordulator sits before the Tonnetz, every note it
plays becomes a move, and the panel's title says so. The sustain pedal works as usual, and
how hard you play each key sets how loud the new notes are.

Like the other MIDI effects, recordings keep the keys you played, `c` on
`[trk fx]` prints the chords into the clip, and `y` / `p` copy the Tonnetz
to another track. It only goes on instruments that play pitches.

---

## Wingman: see another track's keys while you play

You've recorded some chords and now you want a bass line or a melody over
them. The wingman shows you which notes the chords are playing, right on
the piano roll's keys, so you know what to press.

1. Select the track you're going to play (the bass, say), open `[trk fx]`
   and press **`a`**. Pick **`wingman · midi`**.
2. It follows the nearest track above that has notes. To pick another,
   open it with `Enter` and press `h`/`l`, or press `Enter` (or click
   the `source` row) for a list.
3. Play or record. The keys the chord track is sounding light up in a cool
   colour, and the same notes in other octaves light softly. The roll's
   rows are tinted the same way, so you can see where the chords change.
4. The roll's top row names the chord, for example `Am7`, and a beat
   before the next change it shows what's coming: `Am7 → D9`.

A mark on a key you're playing says it fits: `●` when the chords are
playing that very key, `○` when they're playing the same note in another
octave, like a bass playing the root two octaves under the chord. With
the song stopped, the keys show the chord under the roll's cursor, so you
can write notes one at a time.

If the chord track has an arpeggiator, the note it's playing right now
lights bright and the chord it's playing from lights softly, and the name
stays the chord's (`Am7`), not each note of the run.

**What you hear, not what's written.** If the chord track has a pitch
shifter on it, the lit keys move with it: up 3 on the shifter lights keys
3 higher. A harmonizer adds its interval. Automation or an LFO on the
shifter moves them as the song plays. An octave switch on the
instrument (Juno range, Odyssey or TEO-5 transpose, Little Phatty octave)
counts too, and so does a DX7 voice's own transpose and the Phosphor
Synth's oscillators when every one that sounds is tuned the same octaves
away (all at −12, say). When they differ, like the default patch's sub
under the rest, the keys stay where the chord was written.
A pitch shifter on your own track moves them back, so the keys that light
are the keys to press. Your own instrument's octave doesn't move them:
your bass plays the same notes lower, and the `○` shows they fit. A step sequencer track can be
followed too: its pattern lights while it plays.

The wingman makes no sound and changes no notes. `m` turns its lights off
and on, `y`/`p` copies it to another track, and `u` undoes any of it. Audio
tracks and drum kits have no keys to light, so it skips them. If you delete
the track it follows, its panel names it in red — `Keys (missing)` for a
track called Keys — until you pick another, and undo brings the link back.

---

## Song key — keep every note in the scale

Give the song a key, like **D dorian**, and any track set to follow
**scale** snaps its notes into that key — no chords needed.

1. **`Space+1`**, then **`l`** to the **`key`** cell next to the tempo.
2. **`Enter`** turns it on. It starts on your first chord's key, or C
   major when there are no chords. The bar reads `-- KEY --`.
3. **`h`/`l`** move the key up or down a semitone; **`j`/`k`** pick the
   scale: major, minor, dorian, mixolydian, lydian, phrygian, harmonic
   minor, melodic minor, locrian, major and minor pentatonic, blues — or
   `off`, at the top.
4. **`Enter`** or **`Esc`** when you're done. One **`u`** undoes the
   whole change.

Then set a track's follow cell to **scale** (see Following them above).
Wrong notes you play — live, recorded or from the sequencer — land on
the nearest note of the key. Your recordings keep what you actually
played; `c` on the `[trk fx]` tab prints the snapped notes when you want
them fixed.

The key is the floor under the chord track: where there's a chord, its
own scale wins; before the first chord and under `N.C.` the key's scale
is used. Drum Racks and sampler pads never snap.

**In the piano roll**, the key's notes are tinted where no chord is. Press
**`f`** to fold the rows down to just the key's notes — `j`/`k` then step
one scale note at a time and `n` draws on them. A row outside the key
that already holds a note stays, its name in red, so nothing is hidden.
**`f`** again unfolds. One thing folding can hide: under a chord whose
scale leaves the key, a faint ghost note (what the track will play after
following) can land on a folded-away row — your real notes always keep
their row.

The key is saved with the song; songs without one open exactly as before.

---

## Sidechain — another sound ducks this one

The classic pumping: every time the kick hits, the bass dips out of its
way. The compressor does it. Instead of listening to its own track, it
listens to another sound — the **sidechain source** — and turns its own
track down whenever that sound is loud.

**Three steps:**

1. Put a compressor on the bass: select the bass track, `h`/`l` to its
   `fx` cell, `Enter`, pick **comp**. `v` swaps its face for the panel.
2. `j` down to **source** under the **── sidechain ──** heading and press
   `Enter` (or click it). A list opens: `off`, every other track, and under
   a drum kit or a sampler each of its pads. Pick **Drums · kick**.
3. Set **thresh** low (say −30 dB) and **ratio** high (4:1 or more). Press
   play: the bass ducks on every kick and not on the snare.

| Row | What it does |
|-----|--------------|
| `source` | What turns this track down. `h`/`l` steps through the list, `Enter` or a click (or a right-click) opens it. `off` is the compressor hearing its own track |
| `listen` | `Enter` plays the source alone in place of this track, so you can hear what the compressor hears. `Esc` (or stopping) puts it back |
| `sc hpf` | Takes the lows out of what the compressor hears. Off by default; turn it up when a bass-heavy source pumps too much |

The `gr` meter under the panel's title shows the ducking as it happens.

**One pad, not the whole kit.** A drum kit offers each of its sounds on
its own — kick, snare, hats, toms, and any note your clips play. A sampler
offers each pad that holds a sound, named after its sample, or each zone
in keys mode. Only that pad's sound keys the compressor, so the snare no
longer ducks the bass. An ordinary synth track offers just the whole track.

- Every change undoes with `u` and comes back with `Ctrl+R`, and the
  source is saved with the song. Songs from before open unchanged.
- A frozen track's pads can't be picked (it says so): its instrument is
  resting. Unfreeze it first. A source that gets frozen makes the
  compressor hear its own track until you unfreeze, and freezing the
  compressor's own track then keeps exactly that sound.
- One kit or sampler can key up to 16 pads at once, across all your
  compressors. Past that, or on a zone that overlaps one another
  compressor already uses, the line is dimmed in the list with the reason.
- If the pad goes — emptied, or its notes deleted — the source reads
  `pad gone · off` and the compressor rests. Pick another source, or
  undo and the pad comes back keyed.
- Exports and freezes duck exactly as playback does.
- Each compressor has a source of its own: two on one track can duck to
  two different sounds, and copying a compressor copies its source.
- With a source picked, the automatic makeup adds nothing (`makeup` reads
  `0 dB  keyed: no auto`): a ducker turns the track down, not up. Turn the
  `makeup` knob to set some yourself. A song saved before this keeps the
  makeup it had, as a manual setting, so it plays at the level you left it.

---

## Vintage Sampler 1 — the 12-bit sampler sound

An effect that puts any track through the path a sound took in a late-80s
12-bit sampler: grainy, a little buzzy on quiet tails, dark at the top,
with real aliasing when you push it. Put it on drums, a loop, a whole bus.

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter`, then
`j`/`k` to **vintage sampler 1** and `Enter` (or `a` inside `[trk fx]`).
It lands after a compressor and before a tape. `Enter` on its slot opens
the panel; `j`/`k` picks a knob, `h`/`l` turns it, `H`/`L` turns it
further, `Enter` holds it, `Esc` goes back. Every turn undoes with `u`.

| Knob | What it does |
|------|--------------|
| `input` | How hard you hit the converter, −24 to +20 dB. Past full scale it clips |
| `bw` | The bandwidth, 3k to 19.2k. The sample clock runs at 2.5 times it, and the panel shows both: `10.0k · 25k clock`. Lower is darker and grittier |
| `filter` | The machine's own 0–99 low-pass. It reads `open` once it is past the bandwidth |
| `brill` | Tilts the top up or down, about ±10 dB at the very top at ±50 |
| `hiss` | A little analog noise in front of the converter, −80 dBFS to start, so tails fade instead of stopping dead. It rests a second after the track goes silent. `off` at the bottom |
| `mono` | One converter for both sides |
| `output` | The level out, −24 to +12 dB |
| `mix` | Blend with the dry sound. The dry is timed to line up with the sampled sound at every `bw`, so a half mix stays full rather than hollow. At `0` you hear the dry alone at its own level, a fraction of a millisecond late. With `filter` turned down, a half mix dips around the filter's corner, as any blend with a steep low-pass does |

Tips: turn `bw` down to 7.5k for a dusty, old-record top; turn `input` up
for crunch; put it on a drum bus at a 50% `mix` for parallel grit. The word
is always 12 bits — that is the sound, so there is no bit-depth knob.

The converter holds the sound back a sixth of a millisecond; the rest of
the mix is held back to match, bypassed or not, so a dry copy of the
track beside it stays in step. Settings save with the song, copy with the
chain, and freeze and export exactly as you hear them.

---

## Time Processor 1 — chorus, flanger, doubler

Chorus, flanging, doubling, vibrato and Doppler from one effect: two
analogue delay lines of 0.5 to 50 ms, a sweep that moves them, and
feedback. It is inspired by a classic 1970s stereo analogue time
processor, and like that unit it is clean first: wide, quiet and bright at
short delays, darker as a line gets longer, and every sweep a smooth pitch
glide.

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter`, then
`j`/`k` to **time processor 1** and `Enter` (or `a` inside `[trk fx]`). It
lands after a tape and before a delay. `Enter` on its slot opens the panel:
`j`/`k` picks a knob, `h`/`l` turns it, `H`/`L` turns it ten steps,
`Enter` holds it, `Esc` goes back. Every turn undoes with `u`.

**Start from a sound.** The top row, `sound`, steps through fourteen
settings and recalls each one as you land on it: *chorus* (where it
starts), *double track*, *triple track*, *detune*, *flange*, *neg flange*,
*reso flange*, *thru-zero*, *jet sweep*, *vibrato*, *rotary*, *doppler*,
*complex doppler* and *cardboard tube*. A sound sets every knob except
`input` and `output`. Turn anything and the row reads `chorus ·edited`, so
you can still see where you started.

**The panel** is laid out like the unit's front: the sound's name across
the top, the two lines on a time axis with a dot where each one is right
now, then five boxes — **LINE A**, **LINE B**, **SWEEP**, **ROUTING** and
**OUTPUT** — with a ring for every knob and a word for every switch.
`j`/`k` walks them in reading order, box by box; click any ring or word to
pick it, drag to turn it. Beside the input, six **head** lights show how hard
you are driving the lines: the last one lights at the clip. In a small
terminal the panel folds into a list of the same controls.

| Knob | What it does |
|------|--------------|
| `delayA`, `delayB` | Each line's delay, 0.5 to 50 ms, in clean steps, so A and B can be set exactly equal |
| `depthA`, `depthB` | How far the sweep moves each line. It shows the range swept, `3.3–10.7`, and turns red when the sweep hits an end of the range |
| `wave` | The sweep's shape: sine, triangle, square, exp (even in octaves, for a smooth jet sweep), ramp up, ramp down |
| `rate` | The sweep's speed, 0.02 to 20 Hz. Greyed while `sync` is on |
| `sync`, `div` | Lock the sweep to the song's tempo, at a note value. A render sweeps just as playback did |
| `sweepB` | Line B sweeps with A (`same`) or against it (`invert`) |
| `phaseA`, `phaseB` | Flip a line upside down. This also flips the feedback, and `feedbk` says which you have: `pos flange` or `neg flange` |
| `route` | `parallel` (left into A, right into B), `series` (A then B, for taps at A and A+B), `cross` (each line fed back from the other) |
| `feedbk` | Feedback, 0 to 105%. Past 100% it keeps ringing on its own, about 6 dB under full scale, and reads `sings` |
| `bal` | Balance: A against B, both level at `centre` |
| `spread` | Each line's place across the stereo field. At 0 both are in the middle |
| `mix` | Blend with the dry sound. At 100 you hear only the lines (`wet only`), which gives true vibrato |
| `input`, `output` | Level into the lines and out of them |

**Through-zero flanging**: set `delayA` and `delayB` the same, `phaseB`
to `invert`, `spread` 0 and `mix` 100. The two lines cancel to silence, and
the top line says `A and B cancel — move a delay`. Now give `depthB` a
little, and B sweeps through A: the classic tape-flange swoosh. The
*thru-zero* sound does all of this for you.

Tips: *chorus* at 30% `mix` thickens a pad without washing it out;
*double track* on a vocal at 50% makes two takes from one; *reso flange* on
drums, with `rate` synced to a bar, sweeps in time.

When nothing is playing through it and its tail has died away, it rests:
exact silence and no CPU, so exports end cleanly. Settings save with the
song, copy with the chain, and freeze and export exactly as you hear them.

---

## Pitch Shifter 1 — move a track or the whole mix up or down

Pitch a track, a bus or the master up or down — up to an octave either way,
plus cents — and it stays in time with the song.

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter`, then
`j`/`k` to **pitch shifter 1** and `Enter` (or `a` inside `[trk fx]`). It
lands after a time processor and before a delay. `Enter` on its slot opens
the panel: `j`/`k` picks a knob, `h`/`l` turns it, `H`/`L` turns `semi` a
whole octave, `Enter` holds, `Esc` goes back. Every turn undoes with `u`.

**Three modes**, on the `mode` switch at the top:

- **tape** (where it starts): the sound is played faster or slower, as on
  a tape machine, so the pitch is exact and a voice gets bigger and darker
  going down, smaller and brighter going up. The best all-round choice:
  drums, bass, vocals, a whole mix nudged into a new key.
- **harmonizer**: the studio harmonizer, short splices kept in tune, with `feedbk` (each pass
  shifted again — the endlessly falling snare), a `delay` of up to 100 ms,
  and `detune`, a slightly lower twin on the left and a higher one on the
  right for a wide double.
- **clean**: the smoothest on chords and full mixes. `formnt keep` keeps a
  singer sounding like themselves in the new key.

**Start from a sound.** The top row, `sound`, steps through *plain*,
*key up*, *key down*, *octave dn*, *sub*, *fifth up*, *chipmunk*, *giant*,
*slow dive*, *doubler*, *falling* and *keep voice*. Each sets everything,
mode and mix too.

**The panel** shows the pitch strip — the note going in, where you are
sending it, and a dot where the pitch is right now while it glides — and
says what the shift does: with a song key set, `+3 st · C major → Eb major`;
otherwise the interval, `fifth up`. `glide` is how long a pitch move takes,
from a quick 15 ms to a slow two-second dive. Automate `semi` or put an LFO
on it for whammy moves.

**The delay.** Moving pitch while keeping time means listening a little
ahead, so each mode adds a delay, shown at the top of the panel: about
48 ms for tape, 15 ms for the harmonizer and a quarter of a second for
clean. Phosphor holds the rest of the mix back to match, bypassed or not,
so everything stays in time. Change the mode while the song plays and the
whole mix moves to the new delay together, in a 20 ms crossfade: you hear
a moment again (going to a slower mode) or skip one (going to a faster
one) — to or from clean, about a fifth of a second. Clean takes a tenth
of a second to get ready before it comes in, spreading its start-up work
so no moment of audio is asked to do it all at once. If you play live
through it, use the harmonizer: tape's 48 ms is late for tight playing,
and clean is far too late to play along to. Picking either on a track
you are playing says so. (Tape listens that far ahead so it can find a
place to join even an 808's sub, down to 30 Hz, and keep it in tune.)
On a group, the tracks' sends reach the reverb and delay buses early by the
shifter's delay, because they leave before the group's effects.

Settings save with the song, copy with the chain, and freeze and export
exactly as you hear them. On an M1 Max one shifter takes about 2 to 3% of
a core in tape, 1.5% in the harmonizer and 1 to 3% in clean.

---

## Limiter — make a track or the whole song loud without going over

A limiter that never lets the sound past its ceiling — not between the
samples either, where a converter or an MP3 encoder would find a peak the
samples hide. Push the `gain` up and the song gets louder while its loudest
moments are held under the line.

**Add it**: select the track (or the master), `h`/`l` to its `fx` cell,
`Enter`, then `j`/`k` to **limiter** and `Enter` (or `a` inside `[trk fx]`).
It lands last in the chain, after any plugin: it holds the line for
everything before it. `Enter` on its slot opens the panel with the cursor
on `gain`: `h`/`l` turns it a tenth of a decibel, `H`/`L` a whole one,
`j`/`k` picks another knob, `Esc` goes back. Every turn undoes with `u`.

**The knobs**:

- **gain** — how hard the sound is pushed into the limiter, 0 to +24 dB.
  Watch the `GR` meter: that is how much it is taking off.
- **ceil** — the ceiling, in true peak, −1.0 dBTP to start (what streaming
  services ask for). Nothing comes out above it.
- **release** — how quickly it lets go after a peak.
- **clip** — 0 to 6 dB of soft clipping before the limiter. The clipper
  shaves up to that much off the top of each peak and the limiter does the
  rest: louder, with a little grit instead of a little pump. Off by default.

**Four styles**, on the switch at the top (`k` up to it, `h`/`l`):

- **clean** — for the master and anything that must stay itself: a bass is
  never ridden, so it does not distort.
- **punch** — a little louder, the front of each drum hit kept sharp.
- **loud** — the most level, with some grit in the bass as its price.
- **glue** — slow and pumping, the sound of a bus compressor pushed hard.

A style sets the `release`; turn `release` yourself and the title says
`·edited`.

**Listen** (the last row): `Enter` switches between **off**, **matched** —
the limiter at the same loudness as what went in, so you hear what it does
to the sound rather than just "louder" — and **delta**, only what it takes
away (distortion and pumping are easy to hear on their own). The mode tag
says `-- LISTEN: MATCHED --` or `-- LISTEN: DELTA --`. Listening is only
ever for your ears: it is never saved and never exported, and it switches
itself off when you leave the panel.

**On the master** the panel also shows the song's loudness as streaming
services measure it — short-term and integrated LUFS and the true peak —
and what Spotify, Apple Music and YouTube will turn it down by. Being
louder than −14 LUFS buys nothing there: they turn it down to match.
`A` aims the whole song at −14 LUFS: it asks first, works out the exact
`gain` from the whole song (with a progress line; `Esc` stops it and
changes nothing), and sets it as one step `u` takes back. If that would
take more than 12 dB of limiting it asks again, since that will sound
squashed. Aim needs the limiter to be the last effect on the master, its
ceiling at −1.0 or lower and the master fader at 0 dB or lower; if you
change the song while it works, it asks you to aim again rather than set a
gain worked out for something else.

The master keeps its own always-on safety limiter at −1 dB. With the
limiter's ceiling at −1.0 or lower the safety limiter never has anything to
do; above −1.0 the panel warns that the mix is limited twice. It warns too
if the master fader is turned up after the limiter.

**The delay.** To catch every peak the limiter listens a little ahead:
about 6.4 ms, the same at every setting. Phosphor holds the rest of the mix
back to match, bypassed or not, so everything stays in time; a track you
play live through a limiter is heard that much later. A loop circle in the
playground can't hold one, for the same reason.

Settings save with the song, copy with the chain, and freeze and export
exactly as you hear them. Measured on an M1 Max while limiting: under 1% of
a core (about 2% with the clipper on), and nearly nothing on a quiet track.

---

## Vocoder — plug in a mic and make the synth talk

Sing or speak into a mic while you play chords, and the synth says your
words: the robot voice of a hundred records. Your voice decides what is
said, the synth decides the notes.

**Plug in a mic and play:**

1. Plug a mic into your audio interface's input 1 (or use the computer's
   own) and **put on headphones** — the mic must not hear the speakers.
   To listen to the interface rather than the computer's own mic, choose
   it on the **input** row of `Space+G` — see
   [Choose your input and output](#choose-your-input-and-output-a-mic-on-your-interface).
2. Select a synth track, `h`/`l` to its `fx` cell, `Enter`, `j`/`k` to
   **vocoder** and `Enter`.
3. It asks **add a voice track on input 1? y/n** — press `y`. A track
   called `voice` appears under the synth, ready: armed, listening to
   input 1, and muted, so you hear only the vocoder and not your plain
   voice.
4. Hold a chord and sing. The synth talks.

On a computer's own mic and speakers the voice track starts with
monitoring off, as every new audio track does there (the mic would hear
the speakers): put on headphones, select the `voice` track and press `i`.

One `u` takes back the vocoder and the voice track together. If you
already have an armed audio track for your mic, it offers that one
instead (**use 'Vocal 1' as the voice?**) and leaves it as it is. Say `n`
and the vocoder waits, passing the synth on unchanged, until you pick a
voice: `Enter` on its slot, `j` down to the `voice` row and `Enter` — any
track can be the voice, a recording too.

**The panel** shows a bar for each band: your voice bright, the synth dim
behind it. Where the synth has nothing in a band, your voice has nothing
to shape there — a bright, buzzy synth patch talks best. The amber bar at
the right lights on `s` and `t` sounds.

| Row | What it does |
|-----|--------------|
| `sound` | 15 ready-made settings: *plain*, *choir*, *classic 16*, *crisp*, *smooth*, *hi-def*, *radio*, *lo-fi*, *robot*, *singing robot*, *whisper*, *formant up*, *formant down*, *frozen pad*, *talk box* |
| `carr` | What gets shaped: `track` (the synth), `noise` (a whisper), `robot` (one note, set by `note`), `follow` (your own pitch) or `tuned` (your pitch, in tune) |
| `gate` | Below this level your voice counts as silence, so the room and your breathing don't talk. Raise it in a noisy room |
| `attack`, `releas` | How fast each band follows your voice as it gets louder and as it fades. Short is crisp words; long is smooth and pad-like |
| `hold` | `f` anywhere on the panel freezes your voice where it is, so a chord keeps talking after you stop; `f` again lets go |
| `sings` | Whose sound is the voice: `the key` (another track, on a synth track) or `this track` (on a mic's own track) |
| `voice` | The track that sings. `Enter` picks it from a list. On a mic's own track with `carr track`, this row is `source`, the track that is shaped |
| `bands` | 4 to 40. 20 is clearest for words; 10 or 16 sound like the classic hardware |
| `low`, `high` | The lowest and highest band, in Hz: the stretch of the voice the bands cover |
| `width` | How wide each band is. Wider bands blend smoothly; narrow ones ring and sound more robotic |
| `formnt` | Makes the voice smaller (up) or bigger (down) without changing the notes |
| `even` | How much of your voice's tone comes through over the synth's |
| `noise` | Mixes noise into the synth, so even a dull patch has something for the voice to shape |
| `hiss`, `sibil` | Keep the consonants clear: `s`, `t`, `f` |
| `sgate` | On: the consonants speak only while the synth is playing. Off: always |
| `note` | The robot's note (`carr robot`), C1 to C5 |
| `spread` | Spreads the bands left and right, for a wider sound |
| `chorus` | Off, or one of two ensembles, for a lusher, older sound |
| `voicdb` | Mixes in some of your plain voice |
| `mix` | How much of the vocoder you hear against the synth on its own |
| `out` | The level. The vocoder follows how loud you sing, so a quiet mic wants this turned up |

A vocoder goes on a synth track or a mic's audio track. A group, a return
or the master can't take a voice, so they refuse one and say so.

**On the mic's own track** a vocoder needs no synth at all: it starts as
the robot, singing your words on one note (`note`), and `follow` or
`tuned` makes it sing at your own pitch.

**Duck it to the kick.** The vocoder goes first in the chain, so a
compressor after it, keyed to the kick (see
[Sidechain](#sidechain--another-sound-ducks-this-one)), pumps the vocoded
sound. Each effect has its own key, so the two never get in each other's
way.

There is no delay: what you sing comes out at once, so it plays live.
Settings and the voice track save with the song, copy with the chain, and
freeze and export exactly as you hear them. An export or a freeze hears
what is recorded, not the mic: record your voice on the `voice` track
(`R`) first, or the synth exports as silent as it is with nobody singing. On an M1 Max one vocoder
takes about 1% of a core.

---

## Filter — sweep it, wobble it, let the kick open it

The filter every dance record is built on: pull the top off a pad and
bring it back over sixteen bars, wobble a bass in time, or let the kick
open a chord.

1. Select a track, `h`/`l` to its `fx` cell, `Enter`, `j`/`k` to
   **filter** and `Enter`.
2. It starts **open** — a 24 dB low-pass at 20 kHz — so nothing changes
   until you turn it. `j` to `cutoff` and hold `h` until you hear it.
3. Or pick a whole move from `sound` (`h`/`l` on the title row).

| Row | What it does |
|-----|--------------|
| `sound` | 9 ready-made moves: *open*, *slow sweep*, *wobble 1/8*, *auto wah*, *telephone*, *underwater*, *hp pump 1/4*, *s&h burble*, *key opens* |
| `cutoff` | Where it cuts, 20 Hz to 20 kHz: a semitone a press, an octave with `H`/`L` |
| `res` | Resonance. Past 93% it rings on its own, in tune with the cutoff, and the knob turns red |
| `drive` | Pushes the sound into the filter harder: grit and a fatter resonance, at the same loudness |
| `type` | `lp`, `hp` and `bp` at 12 or 24 dB, `notch`, `peak`, and `ladder` (the analog four-pole) |
| `lfo`, `rate`, `phase` | Sweeps the cutoff up and down, up to 4 octaves. `phase` sends left and right opposite ways for a wide sweep |
| `wave`, `sync`, `div` | The LFO's shape (sine, triangle, saws, square, s&h). `sync on` locks it to the song: `div` picks 1/16 to 8 bars |
| `env`, `attack`, `releas` | Opens the filter as the sound gets louder (or closes it, below zero), up to 8 octaves |
| `key` | What the envelope listens to: this track, or another — `Enter` picks one. Key it to the kick and every kick opens it |
| `mix`, `output` | Blend with the dry sound, and the level |

**Automate it.** Every knob takes an automation lane (`A` on the tracks
pane, then `c` on the lane to pick `fx 1 flt · cutoff`) or an LFO (`~`):
draw the cutoff down over the intro. A synced LFO starts where the song
is, so it lands on the beat in playback and in an export alike.

The cutoff glides sample by sample, so even the fastest sweep never
crackles. It adds no delay. Settings save with the song, copy with the
chain, and freeze and export exactly as you hear them. On an M1 Max one
filter takes under 2% of a core.

---

## Saturator — warmth, grit and fuzz at the same loudness

From the faint warmth of tape to a fuzz pedal, a wavefolder or an 8-bit
crunch — and never just louder: the automatic gain keeps the level where
it was, so what you hear when you turn the drive up is the colour.

1. Select a track, `h`/`l` to its `fx` cell, `Enter`, `j`/`k` to
   **saturator** and `Enter`. It starts as a tube, 6 dB in.
2. Turn `drive` and watch the curve bend and the heat lights climb.
3. Or pick a setting from `sound` (`h`/`l` on the title row).

| Row | What it does |
|-----|--------------|
| `sound` | 10 ready-made settings: *tube glow*, *warm tape*, *console*, *hot transistor*, *fuzz box*, *wavefolder*, *radio*, *8-bit*, *lo-fi 12*, *smash* |
| `drive` | How hard the sound hits the curve, 0 to 36 dB |
| `bias` | Pushes the sound off centre for a richer, even-harmonic grit |
| `tone` | Tilts the result darker (down) or brighter (up) |
| `mode` | `tape` (gentle), `tube` (warm, uneven), `transistor` (firmer), `fuzz` (square and buzzy), `fold` (folds back on itself as you drive it) |
| `auto` | On: the same loudness at any drive. Off: louder as you drive, as on the hardware |
| `bits`, `rate` | The crush, with any mode: a shorter word and a slower sample rate. At the top (24 bits, 48k) they are off |
| `mix`, `output` | Blend with the dry sound (in time with it, so no thinning), and the level |

The curves run at four times the rate with a method that keeps the harsh
"folded back" tones out, so even a fuzz stays clean at the top: on a
5 kHz tone everything folded back stays more than 75 dB down up to
24 dB of drive. The crush's grit is on purpose, and it is in tune: it
samples on an exact clock, as a real old sampler does. Its four-times
rate holds the sound back a quarter of a millisecond; the rest of the
mix is held back to match, bypassed or not, so a dry copy of the track
beside it stays in step. Loops take it too. On an M1 Max one saturator
takes 1.5 to 2.5% of a core.

---

## Gate — cut the spill and the hum, or key a snare off the kick

A gate lets sound through only while it is loud enough: the hi-hat
leaking into the snare mic goes, so does the amp's hum between phrases.
Flipped, it ducks instead. Key it to another track and that track opens
it — a pad that only sounds on the kick.

1. Select a track, `h`/`l` to its `fx` cell, `Enter`, `j`/`k` to
   **gate** and `Enter`. It lands first in the chain.
2. Play, and bring `thresh` up until the bar's lit part only crosses the
   bright line on the notes you want. The light says `open` or `shut`.
3. Or pick a job from `sound` (`h`/`l` on the title row).

| Row | What it does |
|-----|--------------|
| `sound` | 8 ready-made jobs: *drums*, *kick*, *snare*, *toms long*, *big gate*, *vocal soft*, *guitar hum*, *duck* |
| `thresh` | The level that opens it |
| `return` | How far under `thresh` it shuts (the dotted line), so a fading note crosses once instead of rattling |
| `range` | How far it closes: `shut` at the bottom, or a gentle dip (−15 dB) for vocals |
| `flip` | `gate`, or `duck`: quieter while the key plays |
| `attack`, `hold`, `releas` | How fast it opens, how long it stays open after the sound drops, how long it takes to close |
| `ahead` | Looks ahead 1 to 10 ms so a drum's first click comes through whole; the rest of the mix waits for it, in time |
| `hp`, `lp` | Filter what the gate *listens to* (not what you hear): `lp` 200 on a kick, `hp` 150 on a snare to ignore the kick |
| `key` | What opens it: this track, or another — `Enter` picks one |
| `listen` | `Enter` plays what the gate hears, filter and all, to set `hp` and `lp` by ear. Off when you leave the panel, never saved |

**Snare keyed off the kick:** on the snare track add a gate, `Enter` on
`key` and pick the kick track. Now the snare only sounds when the kick
does — the classic tight, programmed feel.

Opening and closing never click, and a slow note crossing the threshold
opens and closes once. Settings save with the song and export exactly as
you hear them.

---

## Utility — gain, width, mono bass and phase

The small jobs every mix needs: trim a track, make a pad wider, put the
bass in the middle, flip a microphone's phase. It does nothing at all
until you turn something — not even the last bit of a sample changes.

1. Select a track, `h`/`l` to its `fx` cell, `Enter`, `j`/`k` to
   **utility** and `Enter`. It lands last, just before a limiter.
2. `j`/`k` to a control, `h`/`l` to turn it.

| Row | What it does |
|-----|--------------|
| `gain` | Up or down 36 dB |
| `pan`, `law` | Moves the sound left or right. `balance` turns the far side down; `-3 dB` (like the track's own pan) and `-6 dB` lift the near side. The centre is untouched in every law |
| `width` | 0% is mono, 100% as it was, 200% twice as wide |
| `bass`, `mono` | `mono on` puts everything under `bass` (120 Hz to start) in the middle, so the low end is solid in a club and on one speaker. Only the stereo difference is filtered: a bass that was already centred is untouched |
| `chans` | `stereo`, `left` or `right` on both sides, or `swap` |
| `inv l`, `inv r` | Flip one side's phase (a mic wired backwards, two mics fighting) |
| `dc` | Takes away a DC offset |

Every change glides or crosses over, so nothing clicks, and a control
turned back to where it started takes its stage out again.

---

## Sampler — a sound on every key

An instrument like the others, except the sound is yours. **`Space` then small `a`**,
choose **Sampler**, and the track opens on its **`[pads]`** tab with a
keyboard drawn across it: eighty-eight pads, one per piano key, each holding
up to eight sampled sounds stacked on top of one another, each with its own trigger,
polyphony, choke group, pitch, envelope, level, pan and root — in
milliseconds and semitones, not in percentages of a knob.

Sounds arrive three ways. You pick a WAV out of a list and it lands on the
pad — or type its path, if it lives somewhere no list would show. Or you
point the pad at one of the synths in this box — the Rhodes, the DX7, any of
them — play it, and keep what you played as audio; you can then trim it by
eye and by ear, and what plays is a region of the file rather than a new copy
of it. Or you keep the same performance as a **phrase** — the notes rather
than the audio, replayed live through one instrument, for a pad that costs a
few hundred events instead of a few megabytes.

The same eighty-eight keys read two ways, and `K` swaps between them: a **pad
map**, where every key is its own sound with its own settings, and **keys
mode**, where a stretch of keys is one zone playing one sound transposed from
a root. Drum kit or piano, on the same bed.

### Getting started

1. Press `Space` then small `a`, open the **Samplers** family, `Enter` on **Sampler**. The track arrives
   selected, the pad map open, your controller routed to it.
2. Play a key. The caret `▼` on the keyboard band moves to that pad — on an
   88-key controller that is the fastest pad selector there is. Without one,
   `h`/`l` walk the bed a key at a time and `H`/`L` an octave. The caret
   starts at C4 — middle C — under your hand.
3. Press `a`. A list of `<app dir>/samples/` opens: `j`/`k` to a sound and
   `Enter` puts it on the pad. Type letters to narrow the list, `h` walks up
   a folder and `Enter` on a folder walks into it. For a file that lives
   somewhere else entirely, `/` swaps the list for a typed path — where a
   bare name like `kick` still looks in `<app dir>/samples/` and tries `.wav`
   for you.
4. Play that key again. The pad sounds. Press `a` again to stack a second
   sound on the same pad, up to eight; they play together.
5. `j`/`k` picks a control on the panel, `Enter` holds it, `h`/`l` turns it,
   `H`/`L` strides, `Esc` lets go. Holding is what tells the two jobs of
   `h`/`l` apart: free they walk the keyboard, held they turn the control and
   nothing else sees the key.
6. `t` opens the trim strip over the sound under the cursor. `i` records the
   pad off another instrument. `K` turns the bed into zones.

### The bed, the list and the panel

The keyboard band across the top **is** the kit. A key with sounds on it
lights in the track's colour and carries the number of them on its face; a
key whose file has gone missing is red; the caret marks the pad you are
editing. On a narrow terminal the band scrolls to keep the caret in sight,
and below twelve rows it goes entirely — the panel is what your keys are
typing into, and a keyboard you can see while the control you are turning is
off-screen is the wrong half to keep.

Under it, two columns: every filled pad as a row — its key, what is on it,
how many, how it triggers, and `◎` when it remembers an instrument to record
from — and the panel for the pad under the caret, with the layer list beneath
it, the pad's `◎ source:` line when it has one, and a three-row picture of
the sound the cursor is on under all of that. The head of the list says how
much audio the kit is holding (`12.3 MB held`), counting a buffer shared by
several pads once — a zone across the whole bed costs one sample, not
eighty-eight. The mode tag
in the bottom bar reads `-- PADS --`,
`-- HOLD --` while a control is held, `-- TRIM --` in the strip,
`-- SOURCE --` and a blinking `-- TAKE --` while you are recording.

### Keys mode — zones across the keyboard — `K`

`K` switches the bed between **pads**, where every key is its own sound, and
**keys**, where a stretch of them is a **zone**: one sound, transposed from a
root, the loop brace's shape laid along the keyboard instead of along the
bar. The tag reads `-- KEYS --`. It is a capital on purpose — lowercase `k`
walks the control cursor, and a kit that changed shape under a key you press
all day would change it by accident.

Nothing is destroyed either way. The pad map is still underneath while the
zones play, the zones are still there when you press `K` again, and a session
stores both.

**A sampled piano across the whole keyboard, from a fresh app:**

1. `Space` then small `a`, the **Samplers** family, `Enter` on **Sampler**.
2. Press `K`. The bar reads `-- KEYS --` and the panel says there is no zone
   on this key yet, naming the three keys that make one.
3. Press `w`. A zone covers the whole bed. (`o` covers just the octave the
   caret is standing in.) It takes the sound from the pad under the caret if
   that pad has one; on a fresh track it has none, and the panel says
   `a loads a sound into it`.
4. Press `a`, type the path, `Enter`. Because a zone always tracks the
   keyboard, a file name ending in a note teaches the zone its root as the
   sound arrives — `Piano_C4.wav`, `kick_A#1.wav`, `Strings Eb2.wav`, with
   middle C as C4 — and the flash names the root it learned. A name that is not a note changes
   nothing: `07_Kick`, `TR808` and `C3loop` all leave the root alone, because
   a wrong root retunes every key in the zone.
5. Play. Every key sounds that sample, transposed by its distance from the
   root.
6. If the root is wrong, or the file name taught nothing, press `R` and play
   the key the sound was actually recorded at. The bar blinks `-- ROOT? --`
   while it waits; the key you play becomes the root and does not move the
   caret. `Esc` disarms and changes nothing.

**Splitting the keyboard into ranges.** Walk the caret to the key where the
next sound should start and press `s`. The zone under the caret splits there:
the left half keeps its sound and the root it was tuned to, the right half
starts as the same audio — the same buffers, not a copy — rooted at its own
first key, ready to be retuned with `R` or reloaded with `a`. Split again for
as many ranges as you want. `s` on a zone's own first key is refused in
words, because there is nothing to its left.

**Resizing a zone — the span brace.** `span` is the first control on the
panel, and making or splitting a zone leaves the cursor on it. `Enter` holds it;
then `h`/`l` move the **low** edge and `H`/`L` the **high** one. That is the
loop brace's grammar, so `H`/`L` are the other end of the zone rather than a
bigger stride. An edge stops where its neighbour begins and never pushes it,
and stops at the ends of the bed — when it stops, the bar says which. The
caret rides the edge it is pushing, so the panel never loses the zone you are
moving. A whole run of presses is one press of `u`. `Esc` lets go. Inside a
zone, `w` and `o` throw that same brace across the whole bed or the current
octave rather than laying a second zone over it.

**What the screen adds.** A rule under the keyboard draws each zone as a
brace — `├──┼───┤` — with the tick where its root is, and the root key itself
wears `◆` on the band instead of a layer count. The zone under the caret is
amber; the others are the track's colour. The column that lists filled pads
in pads mode becomes the **zone list**: span, sound, how many layers, root,
and how many keys.

**Everything else is the same keys pointed at the zone instead of the pad.**
`j`/`k` walks its controls, `[`/`]` picks a sound inside it, `a` stacks
another, `t` trims, `n` normalizes, `i` records into it, `m` and `d` mute and
remove a layer. Only two controls differ: `span` is added at the top, and
`keytrk` is gone — a zone always tracks the keyboard, so the switch would be
a control with nothing on the other side of it.

**`D` takes the zone under the caret off the bed**, after a y/n. Capital,
because lowercase `d` still removes one sound from the zone. `u` brings the
whole zone back with its audio.

**Zones may overlap.** Where they do, the leftmost zone covering a key owns
that key's settings — trigger, poly, envelope, level — because a key cannot
have two envelopes, and the zones over it lend only their layers. A lent
layer is retuned by the distance between the two roots, so it still sounds
the pitch you pressed rather than the one the owning zone's root would have
transposed it to. Eight layers is still the ceiling on any one key; past it
the rest are turned away, and the edit that caused it says how many. An edge
that already overlaps its neighbour can move the way that mends the overlap,
never the way that deepens it.

`w`, `o` and `s` pressed in pads mode do not quietly do nothing — they say
`K puts the bed into zones`, which is the key you wanted.

### What a pad does

`j`/`k` walks these, pad controls first and then the selected layer's. In
keys mode the same list belongs to the zone, with `span` at the top of it and
`keytrk` absent.

| Control | What it does |
|---------|--------------|
| `span` | *(keys mode only)* the zone's two edges, low and high. `Enter` holds it and `h`/`l` / `H`/`L` move them |
| `trig` | **one-shot** plays the trimmed region to its end and ignores the key coming up; **gate** sounds while the key is held and runs the release when you let go; **mono** plays like a one-shot but the next note on *any* pad cuts it — last-note-wins across the whole sampler, so only one mono voice sounds at a time (monosynth bass, 808 glides) |
| `poly` | 1–8 simultaneous hits on this pad. Past the limit the oldest is cut with a fade, never a truncation |
| `choke` | mute group, `off` or 1–8. A hit silences every sounding voice on *other* pads in the same group — the closed hat stopping the open one |
| `cycle` | round robin. Off, every sound on the pad that answers the hit plays and they stack. On, one of them answers and the next hit takes the next — eight snares on one key stop sounding like a machine gun |
| `pitch` / `fine` | ±48 semitones, ±50 cents |
| `attack` `decay` `sustain` `release` | up to 10 s a stage, sustain as a percentage. Release is floored at 5 ms by the engine, because a zero release is a click |
| `level` | the pad's gain, from silence through −40 dB up to +12 dB |
| `pan` | twenty detents from the centre to either end |
| `root` | the key that plays the sound untransposed. Defaults to the pad's own key |
| `keytrk` | *(pads mode only)* on, the pad transposes the sound by its own distance from `root` — set `root` to the note the sample actually is and the pad plays it in tune on whatever key it sits on; off, the sound plays untransposed |

The `trig` knob steps one-shot → gate → mono and stops at each end. A
fresh pad is **mono**, so any sound you bring in — a file, a chop, a
recording — stops the moment you play another key: a long sample never has
to be waited out. Set `trig` to one-shot for a pad that should ring on under
the next one (a kick under the hats), or gate for one that stops when you let
go. The rest of a fresh pad: poly 1, no choke, no cycle, no pitch offset,
attack 0, decay 400 ms, sustain 100%, release 60 ms, unity, centred, rooted on
its own key with keytracking off.

In keys mode, a zone made from a fresh pad is **gate** instead: each key
sounds while held and stops when you let go, so chords still work. A zone made
from a pad you set to one-shot or gate keeps it.

### The sounds on a pad

The layer controls — `level`, `pan`, `tune` (±48 st), `fine` (±50 ct), `rev`,
`mute` — are the last six on the panel, and they appear only once the pad has
a sound: a gain knob for a sound that is not there is a control that answers
keys and changes nothing.

`[` and `]` pick which sound they address; `1`–`8` jumps straight to one.
Moving the layer cursor **auditions** that sound on its own, outside the pad's
poly and its choke — a stack of eight is eight names in a list until you can
hear which is which. A muted layer stays silent, and the audition stops the
moment you leave the pads tab.

`m` mutes the sound without taking it off the pad. `d` removes it and asks
first. `u` brings it back with its audio, `Ctrl+R` takes it off again.

Turn `cycle` on and the stack becomes a rotation instead: successive hits hand
out the sounds one at a time, so eight takes of the same snare are eight
different snares rather than one thick one. A muted sound and a sound outside
the velocity window lose their turn rather than spending it on silence, and
where the rotation has got to is the pad's own memory — stopping the transport
does not put it back to the first sound, and neither does editing the pad.
Phrases are never rotated: every one on the pad fires either way.

Sampler tracks are ordinary tracks in every other respect: draw notes in the
piano roll, record from your controller, put effects in front of them. A note
on the track fires the pad for its key.

### The trim strip — `t`

`t` on a sound draws the whole file as a waveform, the region that plays lit
and the cut ends dark, with `[` and `]` on a ruler beneath it sitting over the
two edges. The header names the layer, the nudge unit, the snap and where both
markers are.

- `h`/`l` move the **start**, `H`/`L` move the **end** — the loop brace's
  grammar, so `H`/`L` are the other end rather than a stride.
- `j`/`k` walk how far one press moves: **bar · beat · 1/16 · 10 ms · 1 ms ·
  1 sample** (`j` deeper, `k` wider; it opens on 10 ms). The musical units
  come from the transport's tempo measured against the layer's *own* sample
  rate, so a bar of a 48 kHz loop is a bar wherever it is played.
- Every start nudge plays the region from its new start. A marker is a
  position in a waveform nobody can hear by looking at it.
- `z` toggles the zero-crossing snap, on by default: an edge lands on the
  nearest sign change within 5 ms, and keeps the exact frame you asked for
  when there is none.
- `w` hugs the sound: both markers jump onto the audible part of the
  recording, by the same rule a fresh take is already trimmed by — −48 dBFS
  in with 8 ms of backoff, −60 dBFS out with 20 ms of room. A take that
  opens on a second of room tone, or a reversed one that *ends* on it, is one
  press from its own edges. One `u` puts both markers back; a second `w` says
  the edges are already there and changes nothing; a recording with nothing
  in it refuses in words.
- `r` plays the region backwards. The region, not the file — a trim found
  forwards still means the same audio flipped.
- `t` loops the region while you work on it.
- `Esc` goes back to the pad map and stops the sound.

Trim is never a rewrite: the buffer keeps every sample and the markers say
what plays. The edges cannot cross and stop a millisecond apart, which the
bar says in words. A whole nudge run — however long you hold the key — is one
press of `u`. A sound whose file has gone missing is refused rather than
opened onto an empty pane.

### Chop — cut a recording across the keys — `c`

Put a break — or any recording — on a pad and press `c`. The chop screen
opens: the recording across the pane, a mark at every cut, and a short list
of settings. Nothing on your kit changes until you press `c` again.

- **mode** — *transient* cuts where the hits are. *grid* cuts a loop of so
  many **bars** every bar, half, beat, 1/8 or 1/16. *equal* cuts it into so
  many even **slices**.
- **listen** (transient) — *everything*, *low · kicks*, *mid · snares* or
  *high · hats*. Pick *kicks* and each slice runs from one kick to the next.
- **sensitivity** — turn it up to catch quieter hits, down for only the big
  ones.
- **fit** — keep only the strongest few. Fit 12 is one octave of bigger
  slices.
- **from** — the first key. Slices go up from there, one per key. It starts
  on C2 (MIDI 36, where most slicers start), or on the first free keys
  above it.
- **feel** — *break*: mono — each slice stops the moment any other key plays,
  like one drummer. *melodic*: keys ring while held and can overlap.
- **clip** — set it to *yes* and landing also writes a clip on the track
  that plays the slices back in the recording's own timing, loud hits loud
  and quiet hits quiet. Play it and you hear the recording; move its notes
  in the piano roll and you have rearranged the break. It lands on the next
  free bar, and if the recording is not at the song's tempo the message
  says how many bars it runs.

`j`/`k` pick a row, `h`/`l` change it (`H`/`L` in bigger steps). The keyboard
shows where the chop will land: **amber** keys are free, **red** keys already
hold a sound. A chop never overwrites a sound — move `from`, or clear the key.

On the **cuts** row, `h`/`l` step through the slices and play each one.
`Enter` grabs the cut under the cursor: `h`/`l` move it, `H`/`L` move the
slice's end, `j`/`k` change how far one press goes. `a` adds a cut, `d`
removes one, `p` plays the slice again. Cuts you add or move stay where you
put them when you change the settings.

`c` lands it, and one `u` takes the whole chop back — the clip too. `Esc` leaves with
nothing changed.

`C` chops a file you have not loaded yet: it opens your samples folder
(`/` types a path) and chops the one you pick, without putting it on a pad
first. Every slice shares one copy of the recording, so a long break across
the whole keyboard costs no extra memory, saves as one file, and each slice
is an ordinary sound you can trim with `t`.

### Copy and paste — `y` / `p`

`y` copies the pad under the caret — every sound on it and every setting.
Move to another key and press `p`: that key becomes an exact copy,
replacing whatever was on it. `Y` copies just the one sound under the layer
cursor, and `p` adds it to the key's own sounds instead of replacing them.

The copy keeps working across keys and across sampler tracks until you copy
something else. It costs no extra memory — the copies share the same audio —
and one `u` takes a paste back, `Ctrl+R` puts it back again. In keys mode
the same keys copy and paste a zone's sound.

### The picture under the controls

The pad panel draws the sound under the cursor in three rows, under the
controls and beside the pad list: the whole buffer, the region that plays lit
and the cut ends dark, the `[` and `]` markers under them, and `rev` in the
margin when the layer plays backwards. It is the trim strip's own waveform
seen from further away — the same reduction, cached once — so a glance tells
you whether a pad is holding a hit or a hit with a second of silence in front
of it, without leaving the knobs.

Every waveform — here, in the trim strip and on the chop screen — is drawn
upward from a baseline. The solid part is how loud the sound is at each
point; the light shade above it reaches to its peaks. So even a loud, finished
mix shows its shape: the hits rise, the gaps between them dip, and a long
note's swell and fade are plain to see.

It is a look and nothing else. No key on the pad map addresses it, `t` is
still the editor, and a phrase row or a layer whose file has gone shows its
own words instead of an empty waveform. It is also the first thing a short
pane gives up: the keyboard band says which pad the keys are on and the
panel is what they are typing into, and both outrank a picture of them.

### Phrases — the performance instead of the audio

A **phrase** is a take that was never rendered. The notes are kept exactly as
you played them and replayed, live, through one instrument. Four bars cost a
few hundred events instead of a few megabytes, and the sound comes from a
synth rather than a buffer — so it is still the synth, with its filter still
open, and not a photograph of one.

In source mode (see below), `p` swaps what `r` will land. The banner reads
`take: audio` or `take: phrase` the whole time, because it is the difference
between a pad that costs a buffer and one that costs an instrument, and
finding out afterwards is finding out too late. The pad remembers which,
along with the instrument it was recorded from, so coming back to it a week
later opens the way you left it.

`r`, play, `r` again: the notes land on the pad as a **`phr` row** in the
sound list, named `phrase 1`, `phrase 2`, in one undo step. Four phrases fit
on a pad; the fifth is refused before you play, in words, the same as a full
layer bed. The track's chord and arp devices are baked in exactly as they are
for audio — a phrase recorded over an arpeggiator holds the arpeggio — and a
one-finger phrase teaches the pad its root the way a take does.

**One child instrument per sampler.** Not one per pad: eighty-eight pads with
an instrument each is eighty-eight voice pools, and this one is rendered once
per block however many phrases are running. It is what makes the feature
affordable, and it is the thing to know about it. Landing a phrase points the
child at the instrument that phrase was played on, with the panel you played
it with. Record the next phrase from something else and the child is
*replaced* — every phrase on the kit now plays through the new one — and the
flash says `child is now Rhodes · every phrase plays through it`, because a
silent change to how a whole kit sounds is the kind of thing you discover a
week later.

A phrase's own controls are three, and the three are all there are:

| Control | What it does |
|---------|--------------|
| `vel` | 0–400%, what every recorded velocity is multiplied by. A percentage and not decibels, because it scales what is *played* rather than how loud the result is — there is one shared render for every phrase on the kit, so there is nowhere per-phrase to put a fader |
| `mute` | out of the pad's sound, still in the list |
| `keytrk` | *(pads mode only)* the notes shift by the played key's distance from the pad's `root`. A zone's phrases always transpose, so the switch is not offered there |

The pad's `level`, `pan` and envelope do **not** reach a phrase, and neither
do a layer's `pan`, `tune` or `rev`. They are not greyed out; they are not
there, the same way an empty pad has no layer knobs. What does reach a phrase
is everything about *when* it plays: `trig`, `poly`, `choke`, the transport
stopping and the panic key all treat it exactly as they treat a sample, and
every note a phrase put down is handed back the moment it is cut.

`phr` rows sit after the wav and rec rows in the same list, so `[`/`]`,
`1`–`8`, `m` and `d` are the keys they already were. A row reads its name,
its length in seconds, its `vel` percentage and `phr`; `d` asks before it
removes one, and `u` brings it back with its notes.

Two things a phrase does not do. Moving the cursor onto a `phr` row does not
**audition** it — there is nothing to sound on its own — so it says to press
the pad's key instead of going quietly silent, which would read as an
audition that had broken. And `t` on one says a phrase is notes rather than
opening a waveform of nothing.

**Tempo is baked.** Event offsets are frames, decided when you played, the
same as an audio take. A phrase does not follow a tempo change — it is a
recording, and the sibling it has to sound like is the recording on the pad
beside it. It does follow a change of *device*: the rate it was captured at
is stored with it, so a phrase played on a 48 kHz interface plays at the
speed you played it on a 44.1 kHz one, exactly as a sample does.

Phrases go into the session inline, notes and all, with the child instrument
and its panel. Nothing is written beside the file: a phrase has no audio, so
it has no sidecar.

### Recording the machine into itself — `i`

`i` on a pad asks which instrument to record it from — the add browser with
just the synths and the drum kits (everything in the house except the step
sequencer and the sampler itself); `l` picks one of a synth's patches. `Enter`
and the track
slips into **source mode**: the sampler steps out of the slot and that
instrument plays in its place, through the track's own MIDI effects, inserts,
fader and sends. What you hear is what will be recorded, because it *is* the
track. The pad cursor freezes while the mode is on — your keys are a
performance now — and the banner names the pad waiting underneath.

`r` arms. Play. `r` again ends the take and lands it on the pad as a new
sound, selected, named `take 1`, `take 2`, in one undo step, with its length
and its peak in the flash. `p` swaps what `r` will land — audio, or the
performance itself as a phrase (see above); the banner reads which the whole
time, and the pad remembers it.

**Stopped, the take is free.** Time zero is your first note-on, it ends when
you disarm, and the instrument's tail is rendered out to silence — two
seconds at most. The result is auto-trimmed: the start backed 8 ms off the
first sample above −48 dB so nothing clips a transient, the tail cut 20 ms
past the last sample above −60 dB. It stops itself at 60 seconds and says so.

**Rolling, the take is bars.** The window opens at the next bar line and
closes at the end of the bar you disarm in, so the file is a whole musical
length. Nothing past the loop point is kept and nothing is trimmed — the seam
is the point, and a take that loops has to be cut exactly where the next pass
begins. It stops itself at 64 bars.

- Stopping the transport ends a running take. So does `Esc`, which ends it
  before it leaves the mode — a performance is too expensive to throw away on
  a key that means "back". The second `Esc` is the one that leaves, and
  leaving puts the sampler back with the whole kit replayed onto it.
- A performance on **one** key teaches the pad its root. Keytracking is left
  alone: a root is a fact, keytracking is a decision. A chord leaves the root
  where it was.
- The pad remembers what it was recorded from *and* the panel you recorded it
  with, so `i` again reopens the picker standing on that instrument and the
  next take of the same sound costs one `Enter`. **It says so out loud**, in
  four places: the panel carries a `◎ source: DX7 · i records more` line, the
  filled-pad list marks the pad with `◎` and names the mark in its head
  wherever the column fits, leaving the mode ends with `i returns to DX7`, and the picker itself opens
  titled `source for C4 · now: dx7` with `· this pad's source` beside the row
  the cursor is already standing on. A memory nobody can see is a memory
  nobody uses.
- A full pad refuses the arm before you play, not after. Finding out that a
  pad was full once the playing is over is losing the take.
- Nothing is recorded from the audio thread. What is captured is MIDI with
  its arrival stamps; the audio is rendered afterwards, offline, through a
  fresh copy of the instrument and the track's own chord and arp devices.
  That is why a take can never glitch a performance, why it is bar-exact
  rather than however long the buffer happened to be, and why the same
  performance renders the same file every time.
- Source mode takes three keys on the pad map — `r`, `i`, `Esc` — and answers
  the rest in words. While it is on, every key that edits a pad would be
  editing something you cannot hear.

**Dialling the sound — `Tab`.** The instrument in the slot is a real
instrument with a real panel, and `Tab` is the road to it: from the pad map,
one `Tab` puts you on `[inst]`, and while the mode is on that panel is the
*source* instrument's rather than the sampler's two globals. It is headed
`Phosphor Synth · source for pad C4` so you can see whose panel you are
standing in. `j`/`k` pick a control and `h`/`l` turn it — the same keys as
any other track's panel, because it is the same panel — and you hear every
turn as you make it, since that instrument *is* the track's plugin slot. The
patch selector loads a whole patch here exactly as it does anywhere else.

What you dial is what `r` renders the take through, and the pad keeps it:
landing a take, leaving the mode, or pressing `i` again writes the panel onto
the pad as one undo step — and only if you actually moved something, so a
trip through the mode that changed nothing changes nothing. Come back with
`i` a week later and the sound is the one you recorded with.

Two things worth knowing. `Esc` on that panel means what it means on every
other panel in the box — back out to the track list — and leaves the mode
standing; the mode's own `Esc` is on the pads tab, where the banner offering
it is. And the sampler's own `level` and `vel` are simply not on the panel
while the mode is on, which is the point: they used to be, over a slot
holding a synth, so turning `level` sent an unlabelled patch change to an
instrument nobody was looking at.

One gap, honestly: the preset browser (`Space` then small `w`, or `w` on the
panel) cannot be opened while the mode is on — the panel is on loan to the
source, and a preset loaded there would land on the sampler's track. The
factory patch selector at the top of the panel is how a sound is chosen
here; `w` and `f` say so.

Recording into a **zone** works the same way, and it is how a multisampled
instrument gets built: split the bed with `s`, stand in each range and record
it from the same synth. The one-key performance that teaches a pad its root
teaches a zone its root too, which is exactly the number that range needs.

### Normalize — `n`

`n` on a sound sets its level so the **trimmed** region peaks at −0.5 dB.
That is a gain value, never a rewrite of the audio: the buffer is shared with
the engine and with undo history, and rewriting it would change all of them
destructively for a decision you may want back. `n` again puts the level back
to unity, and each throw is its own undo step.

The level control's ceiling is the ceiling here, because this *is* that
control. Our instruments render with a lot of headroom, so a single quiet
note can want more than the twelve decibels there are — then it goes as far
as it goes and the flash says how far short that left it.

### Files, and what a session keeps

A session stores each sound's **path** — never the audio. A path chosen from
the picker is stored whole, so it keeps pointing at that file wherever the
session is opened; a bare name typed into the `/` prompt stays a bare name
and keeps resolving against `samples/` on any machine. Both beds are stored:
the pad map, the zones, and which of the two the track was in when you saved.

A recorded take has no file until you save. Saving writes it as a 32-bit
float WAV into **`<session>.samples/`**, beside the session file, and stores
the path relative to it — so a project folder can be moved, copied or handed
to somebody else whole. Takes already on disk are not rewritten, so a session
with forty recordings in it does not rewrite forty WAVs every save, and
*Save As* gives the new project its own copies rather than a reference into
the old one's folder. The audio is written before the JSON: the worst crash
leaves an orphan WAV nobody notices, rather than a session naming audio that
is not there.

The same save sweeps out the takes the kit no longer names, so a folder does
not fill up with recordings nothing points at. Only inside that folder, and
only files it wrote itself: a WAV you put in there by hand stays where you
put it, and so does anything outside it.

`Space` then small `w` saves and loads a sampler preset, which is the two globals on the
flat panel — `level` and `vel` — and nothing else. The pads, the sounds on
them, the zones and the takes belong to the session; a preset leaves them
exactly where they were.

A file that has moved is not dropped. The pad keeps it with all its settings,
the key goes red on the bed, the layer list says `missing`, and the status bar
says so on open — the paths are in the debug log. Fix the path or drop the
file into `samples/` and reopen.

WAV in, 16-, 24- or 32-bit integer or float, mono or stereo (anything past two
channels is dropped), up to ten minutes a file.

### Your own drum kits — `Space` then small `w` on a sampler

Pads you like can become a drum kit, and a drum kit can be played on any Drum
Rack track, in this session or any later one, the same way you pick the 808.

**Make one.** Put sounds on a sampler's pads. Press `Space` then small `w`, go down to
`[ save pads as a drum kit ]`, press `Enter` and type a name. The kit keeps
its own copy of every sound, so it still works after the files you loaded
are moved or deleted. A sampler with nothing on it has nothing to save, and
says so.

**Play one.** On a Drum Rack track, turn the `kit` knob past the last machine
(`lofi`). Your kits come next, in name order, and the knob shows the kit's
name. Turn it back to get the machines again. While your kit is on, the panel
says it plays its own samples: only `kit` and `gain` do anything, because the
other knobs shape the machines. `u` undoes the change like any other knob.

**Change one.** On a sampler, press `Space` then small `w`, pick the kit in the
`drum kit` rows and press `Enter`. Its pads land on the sampler (one `u`
takes them back off). Edit them with all the usual sampler tools, then save
it again under the **same name** and answer `y` to the overwrite question.
Any Drum Rack in the open session playing that kit switches to the new
version straight away.

**Delete one.** In the same list, press `d` on the kit. It asks
`Delete drum kit 'name'?  y/n` — `y` deletes it, anything else keeps it.
Deleting cannot be undone, but nothing already made goes quiet: a Drum Rack
playing it keeps playing it, and a saved song keeps its own copy of the kit
in its `<session>.samples/` folder.

Kits live in `<app dir>/kits/` — one `.json` file and one `.samples/` folder
per kit.

### Keys on the pads

| Key | Action |
|-----|--------|
| `Space` then small `a` → *Samplers* → *Sampler* | Make a sampler track; it opens on `[pads]` |
| `h` / `l` | Walk the bed one key |
| `H` / `L` | Walk the bed an octave |
| *play a key* | Jump the caret to that pad |
| `j` / `k` | Pick a control |
| `Enter` | Hold the control — now `h`/`l` turn it, `H`/`L` stride |
| `0`–`9` (on a held `bpm`) | Type the loop's tempo — `Enter` keeps it |
| `Esc` (held) | Let go of the control — `Enter` releases it too |
| `[` / `]` | Pick which sound on the pad the row controls address — layers first, phrases after |
| `1`–`8` | Jump to that sound, and play it |
| `a` | Load a WAV onto this pad — a list of `samples/`; `/` types a path instead |
| `t` | Trim the sound under the cursor |
| `c` | Chop the sound under the cursor across the keys |
| `C` | Pick a recording from `samples/` and chop it |
| `y` | Copy the pad — every sound and setting on it |
| `Y` | Copy just the sound under the layer cursor |
| `p` | Paste on the pad under the caret — a pad replaces it, a sound is added |
| `i` | Record this pad from an instrument |
| `n` | Normalize the sound, or put it back to unity |
| `m` | Mute the sound, keeping its seat on the pad |
| `d` | Remove the sound (y/n) |
| `K` | Switch the bed between pads and keys |
| `u` / `Ctrl+R` | Undo / redo — a removed sound comes back with its audio |
| `Esc` | Back to the track list |

### Keys in keys mode

Everything above still means what it means; these are the four keys a pad map
has no word for, plus the brace.

| Key | Action |
|-----|--------|
| `K` | Back to pads — nothing is lost either way |
| `w` | A zone over the whole bed; inside one, throw its brace that wide |
| `o` | The same for the octave the caret is standing in |
| `s` | Split the zone under the caret at the caret key |
| `D` | Take the zone off the bed (y/n) — `u` brings it back with its audio |
| `R` | Learn the root from the next key you play; `Esc` disarms |
| `Enter` on `span` | Hold the brace — then `h`/`l` move the low edge, `H`/`L` the high one |

### Keys in the trim strip

| Key | Action |
|-----|--------|
| `h` / `l` | Move the start |
| `H` / `L` | Move the end |
| `w` | Hug the sound — both markers onto the audible part |
| `j` / `k` | Nudge unit: bar · beat · 1/16 · 10 ms · 1 ms · 1 sample |
| `z` | Zero-crossing snap on/off |
| `r` | Play the region backwards |
| `t` | Loop the region while you work |
| `Esc` | Back to the pad map, quiet |

The strip owns every key while it is open, including `Tab` — the same bargain
a held knob strikes, and for the same reason. `Esc` is the way out.

### Keys in the chop screen

| Key | Action |
|-----|--------|
| `j` / `k` | Pick a row |
| `h` / `l` | Change the row — on **cuts**, step through the slices and hear each one |
| `H` / `L` | Change it in bigger steps (an octave for keys and counts) |
| `Enter` | Grab the cut under the cursor |
| `h` / `l` (grabbed) | Move the cut |
| `H` / `L` (grabbed) | Move the slice's end |
| `j` / `k` (grabbed) | How far one press moves: bar · beat · 1/16 · 10 ms · 1 ms · 1 sample |
| `Esc` / `Enter` (grabbed) | Let go of the cut |
| `a` / `d` | Add a cut / remove one |
| `p` | Play the slice again |
| `c` | Land the chop on the keys — one `u` takes it back |
| `Esc` | Leave with nothing changed |

Like the trim strip, the chop screen keeps every key until `Esc`, `Tab`
included.

### Keys in source mode

| Key | Action |
|-----|--------|
| `r` | Arm the take; again to end it and land it |
| `p` | Swap what `r` lands: `take: audio` or `take: phrase` |
| `i` | Change the instrument |
| `Tab` | Off the map to `[inst]` — the source instrument's own panel |
| `Esc` | End a running take; again to put the sampler back |

While the mode is on, the sampler is out of the track's plugin slot. Every
other key on the map — `Space` included, from any tab — says so rather than
acting, and the sentence it says names `Tab` as the way to the panel.

---

## Fingers — the practice room

A jazz-piano technique trainer built into the DAW. Press **`Space` then small `f`** on any
instrument track and the practice room opens over it: your MIDI controller
keeps sounding that track's synth — the Rhodes, the DX7, whatever you chose —
while the room listens to what you play and judges it, from the same
microsecond arrival timestamps the recorder uses. Close it and you're back in
the session; nothing you had going is touched.

Everything in the room is **generated, in any key** — no canned lesson
content. The fingerings are the published standards (verified against
conservatory charts), and they're drawn **on the keys**: every target key
lights up with the finger number that belongs on it, 1 = thumb through
5 = pinky, each hand in its own colour.

### Getting started

1. Add or select an instrument track (`Space` then small `a` if you don't have one).
2. Press `Space` then small `f`. The drill list opens.
3. Pick **major scale · C** (the top row), leave it on **RH** and **wait**
   mode, and press `Enter`.
4. Play the scale on your controller. Time stops until you play the right
   note — wrong notes flash, right notes advance. The on-screen keyboard
   shows the next key and the finger to use.
5. When a rep is clean, it rolls straight into the next. Three clean reps in
   a row and the tempo climbs 5 BPM on its own. That's the whole game.
6. When wait mode feels easy, press `w` for **flow**: a metronome rolls and
   every note is judged against the beat — early, late, or on it.

### The drills

| Drill | What it teaches | Level |
|-------|-----------------|-------|
| Major scales (12 keys) | The standard fingerings; thumb-under technique | 1 |
| Harmonic minor scales (12 keys) | Same, with the raised-7th colour | 2 |
| Chromatic scale | The French fingering: 3 on every black key | 2 |
| Hanon no. 1 | Finger independence; the weak 4-5 pair | 2 |
| Major arpeggios | Arm-led hand shifts across octaves | 3 |
| Shell 2-5-1 (cycle of fourths) | Root-3-7 voicings; one voice moves per change | 3 |
| Charleston comp | The first jazz comping rhythm: beat 1 + and-of-2 | 4 |
| Bebop dominant scale | The 8-note scale; chord tones land on downbeats | 4 |
| Rootless 2-5-1 (cycle of fourths) | Bill Evans A/B voicings near middle C | 5 |
| 6th-diminished chords | Barry Harris' moving stairway, harmonized | 5 |
| Enclosures on 3rds | Surround the target, land it on the beat | 5 |

The jazz drills default the click to **beats 2 and 4** — the click is the
drummer's hi-hat, and beats 1 and 3 are yours to feel. `c` cycles the click
through every-beat, 2&4, and off.

### The two modes

- **wait** — time stops until you play the right note. Chords wait for every
  voice to be down. Learn the shapes and the fingerings here.
- **flow** — the metronome rolls (with a four-beat count-in) and every note
  you play is judged against the grid within a ±90 ms window: on it, early,
  or late, each hit marked as it lands.

### The numbers

After every rep the room reports:

- **bias** — your average signed timing error. Negative means you rush,
  positive means you drag.
- **spread** — how consistent you are around your own bias. A steady player
  with a lean beats a wobbly player centred on the beat.
- **evenness** — the variation of the gaps between your notes, as a
  percentage. Conservatory hands measure about 7%; below 8% is what
  "perfectly even" sounds like to a listener.

Each number is in the on-time colour when it's good and the off-beat colour
when it isn't (the colours themselves follow your theme; the key under the
rep strip shows them).

### Reading the screen

- The **WAIT** or **FLOW** tag next to the drill's name says which mode is
  running.
- Above the keys, one word says how the note you just played went:
  **PERFECT**, **GOOD**, **EARLY 34ms** or **LATE 41ms**. Between reps it
  says how the whole rep went, like `CLEAN ✓ 16/16`, or why it wasn't
  clean, like `1 wrong note`. A tempo step (`+5 → ♩=97`) and a new best
  get a tag of their own.
- The keys you should play now are lit in your hand's colour, with the
  finger number on them; the labels under the hands show which colour is
  which hand. A key you press turns the on-time colour if it's right and
  the wrong-note colour if it isn't. A dot under a key means it's down.
- Played notes in the row above the keys take their verdict's colour: on
  time, near the edge, early or late, or wrong or missed. A one-line key
  under the rep strip names each colour.
- In **flow**, a field of small dots near the bottom shows where each note
  landed around the beat: early to the left, late to the right, on the
  beat in the middle. Dots bunched to one side mean you rush or drag; a wide spread
  means you're uneven. The last rep's dots stay up, dimmed, until you play
  the next one.
- The pips (`●●○`) count clean reps toward the next tempo step. The tempo
  bar runs from the drill's starting tempo to its goal, lit up to your
  record, with a dot where you are now.
- In the drill list, each drill shows that bar and twelve dots for the
  keys, in the order `<` and `>` walk them. A filled dot means that key
  has a record.

On a small screen the room keeps the drill, the verdict, the targets and
the keys, and drops the hands, the bar and the hints.

### Progress

- **Three clean reps in a row → the tempo climbs 5 BPM automatically.**
- Your **best clean tempo is saved per drill, per key, per hand** in
  `~/.phosphor/practice.json` — that number is your progress bar, and next
  session each drill starts at your record, not back at the floor.
- `<` / `>` walk the key through the **circle of fourths** (C → F → Bb …),
  the order jazz players practice all twelve keys in.

### Keys in the room

| Key | Action |
|-----|--------|
| `Space` then small `f` | Open the room (on an instrument track) |
| `j` / `k` | Choose a drill |
| `<` / `>` | Walk the key, in fourths |
| `h` | Cycle hands: RH → LH → hands together |
| `w` | Toggle wait / flow |
| `c` | Click: every beat → 2&4 → off |
| `[` / `]` | Tempo down / up 5 BPM |
| `Enter` | Start / stop the drill |
| `Esc` | Stop the drill; again to leave the room |

---

## The playground — launch loops, mix two decks (Space+X)

A screen of circles, each holding a loop: a wav or an mp3, or a clip from one
of your song's tracks (played live by that track's own instrument, so you can
play over it). Click a circle and it plays. Launch a second and you can mix
from one to the other, like a DJ with two decks.

Every loop follows the song's tempo and starts on the next bar, so they are
always in time with each other — no beat matching by hand.

### Getting started

1. Press `Space+X` (or click `playground` at the top left).
2. **Add loops.** Press `a`: pick **a file** for a wav or mp3, or one of your
   song's clips. Each one becomes a circle showing its name, its tempo and
   how many bars it is.
3. **Launch one.** Click it, or `Enter` on it. It plays on **deck A**, and
   its ring drains as its time runs out.
4. **Launch the next.** It goes on **deck B**, quiet for now.
5. **Mix A to B.** Press `m`: the crossfader moves from A to B over 8 bars.
   Or do it by hand — `j` down to the mixer strip and `h`/`l`, or drag the
   crossfader with the mouse.
6. When A stops, **B becomes A**, and the next circle you launch is the new B.

A long file (a whole song) plays once and the ring turns red near its end,
so you know to bring the next one in. A short loop goes round until you stop
it. `o` switches a circle between the two.

### Lay out your circles

The circles start in a grid, but you can put them anywhere, like the blocks
in a node editor:

- **Drag a circle by its name** with the mouse. It follows the pointer
  and lands where you let go. If it would land on (or right against)
  another circle, it moves to the nearest free spot instead — an empty
  ring shows where while you drag. Drag to the edge and the canvas
  scrolls. `Esc` while dragging puts it back. Clicking the ring still
  launches the circle straight away, and clicking the name only picks it.
- **With the keys:** `v` on a circle (`-- MOVE --`), then `h`/`j`/`k`/`l`
  to move it a step, `H`/`J`/`K`/`L` four steps. `Enter` puts it down,
  `Esc` puts it back where it was.
- The wheel scrolls the canvas, and `Shift` with the wheel scrolls across.
  `↓ 3 more` and the like say how many circles are out of sight.
- `h`/`j`/`k`/`l` always go to the nearest circle in that direction.
- A new circle (`a`, or `p` to paste) lands next to the circle you were
  on — where the `+` circle sits.

Each move is one undo step. Where your circles are is saved with the song;
a song you never moved them in opens in the grid, just as before.

### Chains — a set that plays itself

Link circles in the order you want them, and the playground mixes from one
to the next on its own:

1. Put the cursor on a circle and press `L`. Walk to the circle it should
   lead into and press `Enter` (or click it). Or with the mouse: drag from
   the small `○` on the circle's right side and let go on the next circle.
   A wire now runs from one to the other, with an arrow `▸` into the one it
   leads to, and each chained circle shows its place in the chain — `1`,
   `2`, `3` — at its top left.
2. Do the same from that one to the next. Link the last back to the first
   and the set goes round.
3. Launch the first. Under the crossfader, `next in 0:12` counts down to
   the change. Then the next starts on deck B, on the bar, and the mix
   runs; B becomes A, and its own link goes on. `m` during the countdown
   calls the mix off: the next still comes in, and you mix by hand.

Wires are in their chain's colour. A link back to an earlier circle runs
under the circles and comes round into it, so a set that goes round looks
like one. The link that is about to play (and one you are editing or
hearing) is drawn in a thicker line.

Each link has its own transition. `t` (or a click on its wire or on the
circle's number) holds it: `h`/`l` bring the next one in earlier or later (in bars before
the end), `H`/`L` make the mix shorter or longer, `j`/`k` set how many times
a loop plays first. `Enter` keeps it, `Esc` puts it back, `d` unlinks.

**Hear a link before it happens.** `E` plays the circle into the one it
leads to in your headphones only, at the real timing, round and round, while
the room keeps hearing the decks. Change the link with `t` and you hear the
change the next time round. `E` again stops it.

### Beat one, and a nudge

A real track often starts with silence or a pickup, so beat one is not its
first sound. When a file is read, the playground guesses where beat one is
from its first hit. To set it by ear, press `g`: the start of the recording
is drawn under the circles with beat one marked. `h`/`l` move it 5 ms,
`H`/`L` a whole beat, `G` guesses again, `e` lets you hear it, `Enter`
keeps it.

If a deck drifts off the beat while it plays, `.` pushes it ahead and `,`
holds it back, 10 ms at a time (`>` and `<` by a sixteenth of a beat).

### Effects on a loop

Each circle keeps its own effects — the built-in ones a track has: EQ,
compressor, vintage sampler, tape, time processor, delay and reverb (the
pitch shifter stays on tracks, where its delay is kept in time). They belong to the
loop, not the deck: whichever deck plays the circle plays it through them,
and so does the cue, so your headphones hear what the room will.

1. **Pick the circle.** The circle the cursor is on is the active one,
   marked `▸ ◂`. Click a circle, walk to it, or launch it. The `fx` line
   under the circles shows its effects and what it is doing (`deck A`,
   `cue`, `idle`).
2. **Press `Tab`** (or click the `fx` line). The line opens into the
   circle's rack — the same rack as a track's. `a` adds an effect, `Enter`
   opens it, and its knobs turn with `h`/`l`, a click, a drag or the wheel.
   `b` bypasses one, `B` all of them, `[`/`]` move one, `d` removes one
   (it asks first), `y`/`p` copy an effect to another circle.
3. **`Tab` again** goes back to the circles.

Change a knob while the loop plays and you hear it at once. A circle with
effects shows `fx` on its ring. A delay or a reverb rings on after the loop
stops, or after you switch the deck to another circle. A song clip's circle
plays through its track's own effects first, then the circle's. `B` on a
circle is an on/off button for all its effects. Every change undoes with
`u`, and the effects are saved with the song and copied with the circle.

### Record the set

Press `b` to record everything the room hears into a wav file, in the same
folder exports go to. A red `● REC` light shows how long it has run; `b`
again (or a click on the light) stops it and keeps it. It never writes over
another file. A set longer than the 4 GB a wav can hold (about three hours)
carries on in a second file, `-2`; if the disk fills, everything recorded
until then is kept and the bar says so.

### Hear the next one in your headphones first

`e` plays the circle under the cursor in your headphones only (the **cue**),
in time with what is playing, while the room hears the decks. `1` and `2` put
deck A or B in your headphones too.

The headphones need their own output. Press `Space+G` and set **cue**:
**outputs 3/4** on an interface with four outputs, or **split** on a plain
stereo output (your left ear hears the cue, your right ear the main mix).
Until it is set, `e` tells you the cue is off.

### Keys in the playground

| Key | Action |
|-----|--------|
| `h` `j` `k` `l` | Go to the nearest circle that way; `j` with none below goes to the mixer |
| `v` | Move the circle: `h`/`j`/`k`/`l` a step, `H`/`J`/`K`/`L` four, `Enter` puts it down, `Esc` puts it back |
| `Enter` | Launch the circle (on the mixer: the automatic mix) |
| `a` | Add a circle: a file, or a song clip |
| `e` | The circle in your headphones, or out again |
| `x` / `X` | Stop the circle's deck / stop everything |
| `m` | Mix A to B automatically; again stops the mix |
| `1` / `2` | Deck A / deck B in your headphones |
| `q` / `Q` | What a launch waits for: none, a beat, a bar, 2 or 4 bars |
| `[` / `]` | How long a mix takes: 1, 2, 4, 8 or 16 bars |
| `d` | Delete the circle (asks first) |
| `n` | Name it |
| `y` / `p` | Copy / paste a circle |
| `o` | Play once, or loop |
| `{` / `}` | Halve or double its tempo, when the guess was off |
| `L` | Link it into the next circle you pick (a chain) |
| `t` | Its link's transition: `h`/`l` when, `H`/`L` mix length, `j`/`k` plays, `d` unlinks |
| `E` | Hear its link in your headphones; again stops |
| `g` | Set beat one by ear: `h`/`l` 5 ms, `H`/`L` a beat, `G` guesses again |
| `,` / `.` | Nudge a playing deck behind / ahead 10 ms (`<` / `>` a sixteenth of a beat) |
| `b` | Record the set to a wav; again stops and keeps it |
| `Tab` | The active circle's effects (its rack, as a track's); again back to the circles |
| `B` | All of the circle's effects off, or back on |
| `h` / `l` on the mixer | Move the crossfader; `H` / `L` all the way |
| `u` / `Ctrl+R` | Undo / redo any change to the circles, a move or a link included |
| `Esc` | Back out; from the circles, back to the song (the decks play on) |

`Space Space` still starts and stops the song, and `+`/`-` still change the
tempo. Everything is clickable too: a circle launches it, its name only picks
it, the small `◖` beside the name plays it in the headphones, a drag on
the name moves it, a drag from its `○` links it, a click on a wire edits that link; each deck's
`cue` and `■`, the crossfader, `mix`, and the line at the top. On the mixer
strip the circle you picked stays underlined, since `e`, `x`, `d` and the
rest still act on it. Deleting a circle that is playing stops it at once.

The circles are saved with your song. A file that has gone missing keeps its
circle, drawn in red, until it is back.

---

## The Phosphor Deck — an optional controller

The Phosphor Deck is a hardware controller being designed for Phosphor:
knobs, faders, buttons and 16 pads in a case that clamps onto any MIDI
keyboard. You never need one — everything it does, the keyboard does too.

If you build one, plug it in and it just works: Phosphor recognises it by
name, a line above the bottom bar says what is locked and what its eight
knobs turn, and its pads play notes. Its firmware, and how to load it, is in
[`firmware/`](firmware/README.md); its circuit board, ready to send to a board
house, is in [`hardware/deck-pcb/`](hardware/deck-pcb/README.md).

**Its lights follow the screen.** Phosphor lights the deck's buttons to match
what is on: PLAY while the song plays, REC, OVERDUB, LOOP, CLICK and
COUNT-IN when they are on, the function target and track mode you picked,
and the eight track buttons — in SELECT the track you are on, in MUTE, SOLO
or ARM the tracks that are muted, soloed or armed, with a faint glow over
every column that has a track under it. On the step grid the pads show the
steps that are on (accents brightest) and where the pattern is playing; when
the pads play notes they light under your fingers as you hit them.

## Shortcuts, A to Z

Every shortcut, organized by what you're trying to do — Loop under L, Record
under R. Each entry is the complete path from anywhere in the app, no steps
assumed. Four moves cover all the getting-around, so learn these first:

- **`Space+1` / `Space+2` / `Space+3`** jump to the three panes: transport,
  tracks, clip view. You can always start from one of these.
- **In the tracks pane, `j`/`k` choose a track and `Enter` selects it.**
  Selecting a track is the important act: it routes your MIDI keyboard to
  that instrument and opens its panels in the clip view. Notes you are
  holding when you select another track keep playing where they started
  and end when you let go, while new notes play the new track. The
  sustain pedal goes to the selected track too: notes you play on the new
  track are not held by a pedal you pressed on the old one, and lifting
  the pedal releases both. Once selected,
  `h`/`l` walk along its cells: label → fx → volume → mute → solo → arm →
  input (audio tracks) or follow (instrument tracks) → pan → send A →
  send B → clips, and `j`/`k` go to the track above or below on the same
  cell (down a column of faders, or to the clip at the same time).
- **In the clip view, `Tab` cycles its tabs**: `[trk fx]` → `[synth]` →
  `[inst]` → `[piano roll]` → `[settings]`, then round again — with `[seq]`
  after `[synth]` on a sequencer track, and `[pads]` there on a sampler. Keep
  pressing `Tab` until the one you want is lit.
- **`Esc` always backs out one level** — releases a held knob, drops a
  selection, closes a panel, leaves a mode. Lost? Press `Esc` a few times
  and you're back on solid ground.

The arrow keys are `h`/`j`/`k`/`l` everywhere, and `Shift` with an arrow is
the capital (`H`/`J`/`K`/`L`) wherever the capitals move something — a
stride, the far edge, a widened selection. Keys and the mouse work together:
click anything, then carry on with the keys from there.

Below, "select the track" always means: `Space+2`, `j`/`k` to it, `Enter`.
"Open the piano roll" always means: select the track, then `Space+3` and
`Tab` until `[piano roll]` is lit. "Open the pad map" always means: select a
sampler track — it opens on `[pads]` by itself — or, if you have tabbed away,
`Space+3` then `Tab` until `[pads]` is lit.

**Add a track** — From anywhere: `Space` then small `a` opens the add browser. `h`/`l`
move between the families, the instruments and their patches, `j`/`k` move
down a column, `/` searches every patch name, `Enter` adds — right after the
track you are on, armed, panel open, MIDI routed to it. `*` stars a
favourite, `1`–`4` add a recent. The **Tracks** family holds the **Audio
track**, for recording a voice, a guitar or a mic — see
[Adding a track](#adding-a-track--space-then-small-a) and
[Audio tracks](#audio-tracks--record-a-voice-a-guitar-a-mic).

**Add an effect** — Select the track, then `h`/`l` to its `fx` cell and
`Enter`: the effect menu opens. `j`/`k` to choose — audio effects first,
then `chord · midi`, `chordulator · midi`, `tonnetz · midi` and `arp · midi`, which transform
notes before the instrument, and `wingman · midi`, which lights another track's keys
on the roll — and `Enter` adds it. (The same menu opens with `a` from inside
the `[trk fx]` tab.)

**Arm for recording** — Select the track (arming and selecting go together:
MIDI records onto the *selected* track), then press `r`. The dot glows
bright when the track will really receive notes, dim when it's armed but
not selected.

**Audio setup** — `Space+G` from anywhere: the input and output, the
input's meters, the measured latency, `h`/`l` to nudge it, `t` for a test
tone, `o` for where the cue (headphones) goes, `Tab` for the MIDI tab
(the MIDI clock), `Esc` to close. `j`/`k` a row and `Enter` on **input**
or **output** (or `i` / `O`) lists the devices to choose from — see
[Choose your input and output](#choose-your-input-and-output-a-mic-on-your-interface).

**Audio track (record a voice or a guitar)** — `Space` then small `a`, the **Tracks**
family, `Enter` on **Audio track**, then `R` to record and `R` to stop. Loop passes stack as takes: lock the
clip and `[`/`]` pick one, `j`/`k` set its gain. `Enter` on `in1` picks the
input, `i` turns monitoring on and off. Full section:
[Audio tracks](#audio-tracks--record-a-voice-a-guitar-a-mic).

**Arpeggiator** — Add `arp · midi` (see Add an effect). To reach its knobs:
`Space+3`, `Tab` until `[trk fx]`, `j`/`k` onto the arp row, `Enter`. Then
`j`/`k` picks a knob, `h`/`l` turns it, `1`–`4` load instant feels (rhodes
8ths, dilla 16ths, wide updown, chord pulse), `Esc` backs out. The latch
knob keeps a chord running after your hands lift.

**Automation** — Knobs moving over the whole song — a fader ride, a filter
sweep, a send swell, a plugin's knob — are drawn on the tracks pane:
`Space+2`, `A` shows the lanes, `j` onto one, `Enter`, then `h`/`l` and
`k`/`j` draw; `c` picks the control. `Space` then capital `R` (or the orange `auto` on the
transport) plays lanes you overrode by turning their knob. To record a
ride instead of drawing it, `Space` then capital `A` arms the transport's
`write` cell; play and turn the knob (`Space` then capital `W` picks touch
or latch). Full section:
[Automation lanes](#automation-lanes--knobs-moving-over-the-song-a).

**Bounce a track to audio** — Save the song, then in the tracks pane stand
on the track and press `b` (or `Enter` on **bounce** in the `Space` menu): a
new audio track under it plays its sound, and the original is muted. On a
clip, `b` bounces only the clips picked. Capital `B` replaces the track
with its audio (it asks). `u` undoes. Full section:
[Bounce](#bounce--a-track-to-audio).

**Controller lanes** — Open the piano roll, press `A`: a lane opens under the
notes and takes the keys. It opens on velocity; `[`/`]` switch to the
controllers (mod, bend, aftertouch) and, last, `poly at` — the pressure of
the note on the cursor's row. `k`/`j` draw the value up/down
(`K`/`J` bigger), `h`/`l` walk columns, `r` fills a straight ramp back to
your last point, `d` clears a point, `Esc` closes the lane. Click a column
to set it, drag across to draw. Wheels you *play* while recording are
captured automatically; `X` in the piano roll erases a clip's recorded
controllers and its notes' key pressure.

**Chance** — A note or a step that only sometimes plays. Edit mode
(`Space+E`) on a note, or the step grid on a step: `%` steps it down
100 → 90 → 75 → 50 → 25 → 10 → 100. The step panel has a `chance` knob too.
Full section: [Chance](#chance--notes-that-sometimes-play).

**Chord device** — Add `chord · midi` (see Add an effect), then open its
panel exactly like the arpeggiator's: `Space+3`, `Tab` to `[trk fx]`,
`j`/`k` to the chord row, `Enter`. Knobs set the key, scale, color
(triad → 7th → 9th → lush) and voicing; below the split (C4) one key on
your controller plays that degree's whole chord, above it the keyboard
plays normally. Press `e` in this panel for your own progressions (see
Progressions). Its `key` knob set to *chord track* plays in the chord
track's chord instead.

**Chain loops (a set that plays itself)** — In the playground (`Space+X`):
`L` on a circle, walk to the next, `Enter` — or drag from a circle's `○` to
the next with the mouse. A wire shows each link. Linked circles mix into each
other on their own; `t` sets how, `E` previews it in your headphones. See
[The playground](#the-playground--launch-loops-mix-two-decks-spacex).

**Chord track** — `Space+T`, `j` `j` to the chords row: `a` types a chord
(`Cm7`, `C/E`, `N.C.`), `r` learns one from the keyboard (`Enter` takes
it), `P` puts in a saved progression, `Enter` holds a chord for `h`/`l`
(move) and `H`/`L` (its end), `d` deletes, `y`/`p` copy, `f` makes the
track you're on follow them. Full section:
[Chord track](#chord-track--chords-the-other-tracks-can-follow).

**Chordulator** — Add `chordulator · midi` (see Add an effect). Play a chord
below C4 with your left hand, and your right hand's notes move to the nearest
note that fits it. Its panel names the chord you hold. Knobs: `split`, `fit`
(scale / chords), `left` (sounds / silent), `hold`. `y`/`p` on a MIDI effect
in `[trk fx]` copies it to another track. Full section:
[Chordulator](#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss).

**Tonnetz** — Add `tonnetz · midi` (see Add an effect). In layers mode
each octave is a job: A0–B1 a bass note, C2 picks a chord, C3 the single
moves, C4 two-step moves, C5 named moves, C6 moves with colour, C7 the
voicing. Every move is voice-led, so few notes move at a time. Simple mode
is one octave of moves repeated; pads mode makes a grid controller the map
itself; grid mode makes every key a chord, one row of the map an octave.
Its panel draws the map with your chord lit and every key's
destination labelled. Knobs: `mode`, `split`, `start`, `low`, `high`,
`voicing`, `bass`, `chord` (triad, 7th, in key, 9th, 11th, 13th, 6th,
add9, dom7, sus, dim, ø7, aug), `latch`, `trail`, `pads`, `first`, `keys`. On
the panel `g` goes home, `G` makes this chord home, `x` stops a latched
chord, `r` learns a pad grid; click a triangle to play it. Full section:
[Tonnetz](#tonnetz--walk-from-chord-to-chord-one-key-a-move).

**Chop a recording** — On a sampler's pad map, `c` chops the sound on the
pad under the caret, or `C` picks a file from `samples/` to chop; on an
audio clip in the tracks pane, `C` chops what the clip plays onto a new
sampler track under it. Pick how it
cuts (`listen: low · kicks` cuts from kick to kick), `c` lands one slice per
key from C2 up, `u` takes it back. A chop never overwrites a sound. Full
section: [Chop](#chop--cut-a-recording-across-the-keys--c).

**Clip loop** — Select the track, `h`/`l` to a clip of notes, `Enter` to
hold it, `o`: the clip loops as long as it is, and `Shift+L` then stretches
it with the start repeating. `o` again stops the loop. Full section:
[Clip loop](#clip-loop--a-clip-that-repeats-its-start-o).

**Clips (move, stretch, trim)** — Select the track, `h`/`l` along to its
clips, and on a clip press `Enter` to lock it. Now `h`/`l` moves it (past
other clips too — see [Moving clips](#moving-clips-over-other-clips)),
`J`/`K` takes it to another track, `Shift+H/L` stretches its right edge,
`Ctrl+H/L` trims its left, `d` duplicates it, `Esc` releases. Shrinking
hides notes rather than deleting — stretch back out and they return.

**Comp (the best bar of every take)** — Loop-record an audio track a few
times, lock the clip (`Enter`), press `e`: a row for each take opens under
the track. `j`/`k` pick a take, `Enter`, `h`/`l`, `Enter` swipe it in,
`t` puts it over the brace, `c` prints the comp. See
[Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-).

**Copy a clip** — Lock the clip as above (or just stand on it), `y` yanks
it, `p` pastes it after the current clip, `P` pastes onto *another* track
at the same bars, and `p` on a track's name pastes at the playhead. A paste
covers what is there, as a move does.

**Several clips** — On a clip, `H`/`L` widens the selection to the next
clip and `J`/`K` to the clip on the track below or above; `Ctrl`+click
(on a Mac `Shift`+ or `Option`+click) adds one; a drag on an empty stretch of lane draws a box. `y`, `d`, `Space d`
and a drag then act on all of them. `Esc` clears.

**Clip snap and the magnet** — In the tracks pane, `#` (or `Space` `#`)
turns snap on or off for clips. On, they step on the grid and an edge near
another clip, the playhead or the loop brace is pulled onto it. Off, the
ruler says **snap off** and clips go exactly where you put them. `` ` ``
steps the grid — auto, bar, 1/2, beat, 1/8, 1/16, 1/32, 1/4T, 1/8T,
1/16T — and `Space` `` ` `` (or **grid ▸** on the right-click menu) lists
them. See
[Snap](#snap--clips-on-the-grid-or-free-).

**Copy a sampler pad** — On a sampler's pad map, `y` copies the pad under the
caret with every sound and setting, `h`/`l` (or play a key) to another pad,
`p` pastes — replacing what was there. `Y` copies one sound instead, and `p`
adds it to the pad. Works across sampler tracks; `u` undoes a paste.

**Copy a CS-80 channel** — Select the CS-80's track, `Space+3`, `Tab` until
`[inst]`, `]` to a channel page (`I VCO` … `II TOUCH`). `y` copies the whole
channel, `]` or `o` to the other channel, `p` pastes it there; `u` undoes.
`o` alone jumps to the same control on the other channel. See
[The CS-80](#the-cs-80).

**Copy an arrangement** — Select the track, `h`/`l` to its *label* cell,
`y` yanks every clip on the track. Then select the destination track,
`h`/`l` to its label, `P` lays the whole arrangement at the same bars —
the layering move.

**Copy an effect or a whole chain** — In a rack, `y` on an effect and `p`
on another strip pastes it after the cursor; `Y` and `P` copy and put down
the whole chain, asking before it replaces one. Tracks, returns, groups and
the master all take them.

**Copy the loop section** — See Loop: the brace lifts and stamps sections.

**Copy, cut and paste the usual way** — `Ctrl+C`, `Ctrl+X` and `Ctrl+V`
work wherever `y` and `p` do, and do the same; `Ctrl+Z` undoes, `Ctrl+Y`
redoes. `Ctrl` works on a Mac too; `Cmd` needs a terminal profile. See
[Copy and paste the usual way](#copy-and-paste-the-usual-way--ctrlc-ctrlv).

**Count-in** — `Space+C`, or click the `cnt` cell beside `click` on the
transport: off → 1 → 2 → 4 bars (a right-click steps back). Then `R`, or
arm recording (`Space+R`) and press play (`Space+P`): the bars click down
before the take rolls. `Esc` or any transport key cancels mid-count. See
[Count-in](#count-in--a-bar-of-click-before-you-record-spacec).

**Delete** — `Space+D` deletes whatever is selected — track or clip — with
a y/n confirmation. Inside modes, `d` deletes the thing under the cursor:
a note in edit mode, an effect in the chain, a chord row in the
progression editor, a sound on a sampler pad.

**Downbeat (where beat one is in a file)** — In the playground, `g` on a
file's circle: `h`/`l` move beat one 5 ms, `H`/`L` a beat, `G` guesses it
again, `Enter` keeps it. See
[The playground](#the-playground--launch-loops-mix-two-decks-spacex).

**Dream Synth (split and layer your sounds)** — `Space` then small `a`,
**Synths**, **Dream Synth** (under *your own*). On its `[inst]` tab: `a` on
the bank row makes a bank, on the patch row a patch, on a layer row a layer
from your favourites, any synth or **External synth**. `h`/`l` walk the
layer's columns, `Enter` holds one (keys: `h`/`l` low edge, `H`/`L` high
edge), `r` learns a zone from two keys, `[`/`]` step patches, `v` is the
stage view. A program change from your controller picks patch N+1. Full
section: [Dream Synth](#dream-synth--your-sounds-split-across-the-keys).

**Duplicate a track** — Select the track, press `D` (capital). Instrument,
panel, effects, mix and clips all copy to a fresh track directly below,
unarmed. One `u` removes it.

**Duplicate notes** — Open the piano roll, highlight the notes (`H`/`L`),
press `D` (or `Ctrl+D`): a copy right after them, the highlight on the
copy, so `D` again makes another. See
[Note tools](#note-tools--quantize-swing-groove-legato-strum-q--).

**Draw an LFO's shape (Wavetable)** — Select the Wavetable's track,
`Space+3`, `Tab` until `[inst]`, `v` for the panel, `]` to an LFO's page,
`e`: `h`/`l` pick a point, `Enter` holds it and `h`/`l`/`j`/`k` move it,
`,`/`.` bend the line, `a` adds and `d` deletes a point, `Esc` to finish.
See [The Wavetable](#the-wavetable).

**Edit notes** — Open the piano roll, then `Space+E`. The cursor now hops
*between notes*: `h`/`l` nearest note left/right, `j`/`k` nearest above/
below. `Enter` selects the note under the cursor; `Shift+direction`
selects as you sweep. With notes selected, plain `h`/`l` moves them by a
grid step and `j`/`k` by a semitone; `Shift+H/L` stretches them. `,`/`.`
nudge velocity (`<`/`>` in strides), `m` mutes a note without deleting it,
`d` deletes, `Esc` steps back out, and `Esc` again leaves edit mode.

**Effect panels** — `Space+3`, `Tab` until `[trk fx]`: the chain lists
every effect on the selected track, MIDI effects on top. `j`/`k` chooses a
row, `Enter` opens its panel (`j`/`k` control, `h`/`l` adjust, `H`/`L`
strides, `Enter` holds a knob, `Esc` releases then closes), `m` mutes the
effect in place, `[`/`]` reorder audio effects, `d` removes with a
confirmation, `c` prints the MIDI effects into the clip as real notes,
`y`/`p` copy a MIDI effect onto another track. The EQ, compressor, reverb
and delay open on their face — see Faces.

**Faces (a device's picture and eight knobs)** — Select the track, `Space+3`,
`Tab` until `[inst]` — or open an effect from `[trk fx]`. `j`/`k` picks a
knob, `h`/`l` turns it (`H`/`L` bigger), `[`/`]` pages, `Enter` types a
value, `{`/`}` the device before or after, `v` swaps to the full panel and
back.

**Organ drawbars (B3)** — Select the organ's track, `Space+3`, `Tab` until
`[inst]`, `]` to a drawbar page (`-- DRAWBARS --`). `h`/`l` picks a bar,
`j` pulls it out and `k` pushes it in (`J`/`K` all the way), digits `0`-`8`
set bars left to right (`888000000`), `Enter` types the whole set, `y`/`p`
copy a set onto another, `t` switches the Leslie fast and slow, `T` stops
it. See [The B3 organ](#the-b3-organ).

**End of the song** — `Space+T`, `k` to the sections row, walk to the bar,
`e`. Exports, freezes and the whole-song brace stop there; `e` again on the
same bar takes the mark away.

**Euclidean rhythms** — Open a sequencer's grid, `j` down to the row's
panel, `h`/`l` to `hits`, `Enter`: `h`/`l` spread one hit fewer or more
evenly over the pattern. `rot` beside it, or `<`/`>` on the grid, turns the
row a step. See [Euclidean rhythms](#euclidean-rhythms--spread-hits-evenly-with-one-knob).

**Export (the song as a file)** — `Space` then small `b` from anywhere, then `Enter`:
the song goes to `~/Music/Phosphor/<song name>.wav`. `j`/`k` picks a row,
`h`/`l` changes it — the whole song or the loop brace, WAV or MP3 or both
or MIDI, the rate — and `Enter` on `to` picks the folder and name. `Esc`
cancels a running export. Full section: [Export](#export--the-song-as-a-file).

**External synth (MIDI out)** — `Space` then small `a`, **Tracks**,
**External synth (MIDI out)**. On its `[inst]` tab `Enter` on **port**
picks the synth's MIDI port; `j`/`k` and `h`/`l` set channel, bank,
program and latency. Full section:
[Hardware synths](#playing-your-hardware-synths--midi-out).

**Import a MIDI file** — `Space+I` from anywhere: the list of `.mid` files,
`j`/`k` to pick, `Enter` to bring its tracks into the song at the playhead's
bar (`/` types a path). `u` takes the whole import back. `Space+O` on a
`.mid` opens it as a new song instead. Full section:
[MIDI files](#midi-files--bring-a-song-in-send-one-out).

**Import a WAV or MP3** — `Space+I` from anywhere, or `I` on the tracks
pane: `Enter` on a `.wav` or `.mp3` lands it at the playhead, on the audio
track you are on or a new one below; or drop the file on the window. A
loop comes in synced to the tempo. A progress line shows while it reads;
`Esc` stops it. `u` takes it back. Full section:
[Import a WAV or MP3](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i).

**Fades and crossfades (audio clips)** — Select the track, `h`/`l` to an
audio clip, `Enter` to lock it, `f`: the `-- FADES --` mode. `h`/`l` set
the fade-in, `H`/`L` the fade-out, `j`/`k` the shape, `x` crosses with the
clip it butts, `Backspace` clears, `Esc` is done. `F` (on the locked clip)
fades to the playhead. Or, on the locked clip, drag its top corner. See
[Fades and crossfades](#fades-and-crossfades--smooth-edges-on-audio-clips-f).

**Favourites (instruments, kits, patches, presets)** — `*` stars a sound
wherever it is: on an instrument's panel (`Space+3`, `Tab` to `[inst]`) the
patch or preset it plays; in the add browser (`Space` then small `a`) the row
under the cursor — an instrument, a kit, or one patch in its patch list; in
the preset window a preset. `Space` then capital `F` lists every star of every instrument, grouped by instrument: `Enter` loads
one onto the track (or adds a track when it is another instrument's), `a`
adds a track, `d` takes the star off (it asks), `/` finds. The add browser's
**Favourites** family is the same list. Kept on this computer, not in the
song; a star whose sound has gone shows red.

**Fingers (practice room)** — Select an instrument track, then `Space` then small `f`
from anywhere. `j`/`k` pick a drill, `<`/`>` walk the key through the
circle of fourths, `h` cycles RH → LH → hands together, `w` toggles wait
mode (time stops until you play the right note) and flow mode (the click
rolls and you're judged), `c` cycles the click (every beat / 2&4 / off),
`[`/`]` set the tempo, `Enter` starts, `Esc` stops and then leaves. Three
clean reps in a row raise the tempo 5 BPM; your best clean tempo is
remembered per drill, per key, per hand.

**Fold the piano roll to the key** — Open the piano roll, press `f`: only
the song key's notes keep a row (and any row that holds a note, named in
red). `f` again unfolds. Needs a key — see Key.

**Fit notes to the key** — Open the piano roll, highlight the notes (or
none, for the whole clip), press `F`: each to the nearest note of the key,
or of the chord on the chord track where it starts.

**Follow the chords** — Select an instrument track, `h`/`l` to the cell
after the arm switch (`fol`), `Enter` steps off → scale → chords →
voicing. `c` on the `[trk fx]` tab prints the followed notes into the clip.

**Freeze a track** — Save the song, then in the tracks pane stand on the
track and press `F`; `Esc` on its row while it renders asks whether to cancel. The row says `frz`.
`F` again (or `u`) unfreezes.

**Go to a bar (piano roll)** — Open the piano roll, press `G`, type the
bar number (the song's, as on the transport), `Enter`. See
[Long clips](#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

**Grid and snap** — Select the track, `Space+3`, `Tab` until `[settings]`:
`j`/`k` between grid, snap, default velocity and record quantize; `h`/`l`
change each. In the piano roll itself, `#` turns its snap on or off. The
loop brace's own grid is `g` inside the loop editor (see Loop).

**Group tracks** — In the tracks pane, `Shift+J`/`Shift+K` select a run of
tracks, `g` groups them under one fader, `f` folds the group, `G` ungroups.

**Groove (swing a clip)** — Open the piano roll, press `;`: swing on 1/16
or 1/8 and a push in milliseconds; the clip plays it, the notes stay put.
`c` in the card writes it into the notes.

**Humanize, strum, legato, glue, reverse, invert** — Open the piano roll,
highlight the notes, press `?` (or right-click the empty grid) for the
notes menu. Legato is `E` and chop is `t` straight from the roll.

**Help** — `Space+H` from anywhere. `j`/`k` picks a topic, `Enter` opens
it, `Esc` closes.

**History** — `Space+Z`: every undo step, newest first; `Enter` on one moves
the song there. Full section: [Undo history](#undo-history--spacez).

**Jump to a section** — `'` then the section's number (`0` is the tenth),
from any pane: at the next bar while playing, at once when stopped. `Esc` cancels a jump that is waiting.

**Jump** — In the piano roll, `g` jumps the cursor to the playhead's
column, landing on a sounding note. Digits `1`–`9` jump straight to a
numbered clip (selected track), column (piano roll), or step (sequencer).

**Keep what you just played** — `Space+K` (capital K): what you just played,
recording or not, becomes a clip on the track you played it to — where you
played it, or at the playhead's bar when stopped. Always layers; one `u`
undoes it. See [Keep what you just played](#keep-what-you-just-played-spacek).

**Key (the song's key)** — `Space+1`, `l` to the `key` cell, `Enter`:
`h`/`l` move the key a semitone, `j`/`k` pick the scale (`off` is at the
top), `Enter` or `Esc` when done. Tracks that follow **scale** snap to it
wherever there's no chord. See [Song key](#song-key--keep-every-note-in-the-scale).

**Layers (stacking sounds on a pad)** — Open the pad map, walk to a pad with
`h`/`l` (or play its key), and press `a` once for each sound you want on it —
up to eight, and they play together. Any phrases on the pad (see Phrases)
sit in the same list after them, four more at most. `[`/`]` pick which row
the panel's bottom controls address and `1`–`8` jump straight to one; a
sampled row you land on plays once on its own, so you can hear which is
which. `m` mutes one without taking it off the pad, `d` removes it after a
y/n, and `u` brings it back with its audio. The pad's `poly` control says how many hits
can overlap and `choke` puts pads in a mute group, the way a closed hat stops
an open one.

**LFO (a knob that moves by itself)** — Put the cursor on any knob — an
instrument's control in `[synth]` or `[inst]`, an effect's in its panel, a
track's fader, pan or send — and press `~`: it wobbles around where you set
it. `~` again opens its panel (`-- LFO --`): `j`/`k` pick shape, sync, rate,
depth, phase, `h`/`l` turn (`H`/`L` stride), `Enter` holds, `m` mutes, `d`
removes, `y`/`p` copy and paste its settings, `Esc` closes. `Space+3`, `Tab`
to `[trk fx]` lists a track's LFOs under its effects. Full section:
[LFO](#lfo--a-knob-that-moves-by-itself-).

**Library (search every sound)** — `Space` then capital `L` from anywhere,
and type: every synth's patches, your presets, the kits, the effects'
sounds and your plugins, best match first, typos forgiven. `↑`/`↓` move,
`Enter` loads the sound here (or on a new track when it is another
instrument's), `Ctrl+T` always adds a track, `*` stars, `Tab` narrows,
`Esc` clears then closes. Full section:
[The library](#the-library--search-every-sound-space-then-capital-l).

**Load a sound onto a pad** — Open the pad map, put the caret on a pad —
`h`/`l` walk a key, `H`/`L` an octave, or just play the key on your
controller — and press `a`. A list of `<app dir>/samples/` opens: `j`/`k` to
a sound, `Enter` lands it. Type letters to narrow the list, `h` goes up a
folder, `Enter` on a folder walks into it, `Esc` cancels. If this session has
recorded takes, its own `<session>.samples/` folder is the first row. For a
file somewhere no list would show it, `/` swaps to a typed path — where a
bare name like `kick` still looks in `<app dir>/samples/` and tries `.wav`.
The sound lands as a new layer and the panel points at it. WAV files only, up
to ten minutes. See [Sampler](#sampler--a-sound-on-every-key).

**Linked clips** — Select the track, `h`/`l` to a clip of notes, `Enter`
to hold it, `D`: a linked copy lands straight after it. Or `Y`, then `p` or
`P` somewhere else. Edit one and every copy changes. `c` on a held copy
prints it as a clip of its own. Full section:
[Linked clips](#linked-clips--one-clip-in-several-places-d-y).

**Loop effects (effects on a playground circle)** — In the playground
(`Space+X`), put the cursor on a circle and press `Tab` (or click the `fx`
line under the circles): its rack opens, the same as a track's — `a` adds,
`Enter` opens an effect's knobs, `b`/`B` bypass one/all, `d` removes. `Tab`
goes back. The effects play wherever the loop plays, the cue included. See
[Effects on a loop](#effects-on-a-loop).

**Long clips (piano roll)** — Open the piano roll: `z` / `Z` zoom, `w` the
whole clip, `G` a bar, `(` / `)` the track's previous / next clip; the
strip at the top is the whole clip to click and drag. See
[Long clips](#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

**Loop** — `Space` then small `l` (capital `L` is the library) from anywhere focuses the loop brace; `Enter` toggles
looping on/off. `h`/`l` move the start marker, `H`/`L` the end, and `g`
cycles the marker grid — bar → beat → 1/8 → 1/16 → 1/32 — so the brace can
close down to a single thirty-second. `j`/`k` slide the whole brace along the
song; `J`/`K` leap it by its own length. Then the scissors: `y` lifts
everything between the markers on every track, `x` cuts it (one `u` restores
every track at once), `p` stamps the lifted section at the brace — replacing
what's under the stamp, then leapfrogging forward so `p p p` lays copies back
to back — and `P` layers it over what's there instead. `Esc` leaves the brace
focused where you put it.

*Any size, quickly.* Type a number before a key to do it that many times:
`8L` stretches the end eight steps, `4p` stamps four copies in a row (one `u`
takes all four back). `c` wraps the brace around a clip on the track you are
on — the one the brace is in, or the next one — whatever its length, and `a`
wraps it around the whole song. While the editor is open the brace shows as a
band down every track, exactly as wide as it is, so a thirty-second is as
visible as thirty-two bars; `z` zooms the lanes to fit it.

**MIDI clock (drum machines in time)** — `Space+G`, `Tab` to the MIDI
tab, `j`/`k` to a port, `Enter` for off / while playing / always, `h`/`l`
its offset. Full section: [MIDI clock](#midi-clock--drum-machines-in-time).

**MIDI learn (your own controller)** — Point at a control (an instrument
panel row, a plugin effect's panel row, a track's `vol` / `pan` / `snd`,
the transport's `rec` / `loop` / `met`), press `M`, move a knob or press a
pad. `Space+C` lists what is learned; play, stop and next track are taught
from there. See
[MIDI learn](#teaching-it-your-knobs-and-pads--midi-learn-m).

**Master effects (an EQ, a limiter on the whole mix)** — `Space+2`, `j`
down to the master (row **M**), `Enter`, `l` to `fx`, `Enter`: its rack,
with the add menu on it. See
[Sends, returns and the master](#sends-returns-and-the-master) and the
[Limiter](#limiter--make-a-track-or-the-whole-song-loud-without-going-over).

**Master loudness (LUFS, true peak)** — Open the master's rack as above,
then `l` to its page: momentary, short-term and integrated LUFS and the
true peak. `Enter` there measures again from now.

**Meters** — Every track header has one, and the master's is at the top
right. The tick holds the last peak, the number shows the loudest since you
pressed play, and the red light means the track hit full scale. Starting
playback clears them. See [The main screen](#the-main-screen).

**Metronome** — `Space+M` toggles the click while playing. The practice
room's click is its own (see Fingers).

**Mixer (every strip side by side, the EQ knobs)** — `Space+4` from
anywhere. `h`/`l` pick a strip, `j`/`k` a control (EQ in, low cut, HIGH,
MID and its frequency, LOW, the sends, pan, mute, solo, arm, the fader);
`Enter` holds it and `k`/`l` turn it up, `h`/`j` down (capitals for big
steps), or flips a switch; `Backspace` resets it; `m`/`s`/`r` mute, solo,
arm; `e` EQ in/out; `y`/`p` copy an EQ to another strip; `Esc` lets go,
then goes back. See The mixer.

**Mix two loops (DJ style)** — In the playground (`Space+X`): launch one
circle, then another — the second waits on deck B. `m` crossfades A into B
over 8 bars (`[`/`]` change it), or `j` down to the mixer and `h`/`l` the
crossfader yourself. See Playground.

**Modulation (Wavetable)** — Select the Wavetable's track, `Space+3`, `Tab`
until `[inst]`, `v` for the panel, walk to a knob, `a`: `j`/`k` a source,
`Enter`, `h`/`l` how far it moves the knob, `Enter` keeps it. `A` on the
knob lists what moves it. See [The Wavetable](#the-wavetable).

**Motion (sparks and glow)** — On full to start; `Space+*` steps it off → calm → full. See
[Motion](#motion--the-screen-moves-with-the-music-space).

**Move circles (the playground's canvas)** — In the playground
(`Space+X`): drag a circle by its name and it lands where you let go. Or
`v` on it, `h`/`j`/`k`/`l` to move it (`H`/`J`/`K`/`L` four at a time),
`Enter` to put it down, `Esc` to put it back. See
[The playground](#the-playground--launch-loops-mix-two-decks-spacex).

**Mono check (hear the mix in mono)** — `Enter` on the master row's `mono`
cell. `-- MONO --` shows while it is on; exports stay stereo.

**Mouse** — Always on alongside the keys. Click a track, a clip, a tab, a
transport switch, a knob, a list row or a hint on the bottom bar: it does
what the key for it does, and the keys carry on from there. A click outside
a mode leaves it as `Esc` would.
Double-click is `Enter`, the wheel scrolls (and turns a knob you have
picked). Drag notes, steps, clips, the loop brace and knobs — a note by its
middle to move it, its end or its first cell to resize it; right-click
deletes a note. `Space` then capital `M` turns it off or on; `Shift`
while dragging selects text. See
[Using the mouse](#using-the-mouse--click-what-youd-press).

**Mute** — `m` mutes whatever you're standing on: a selected track, a
sequencer lane, an effect in the chain or its open panel, a single note in
edit mode, a sound on a sampler pad. `s` solos tracks and lanes the same way.

**Normalize a sound** — Open the pad map, `[`/`]` to the sound you mean,
press `n`: its level is set so the trimmed region peaks at −0.5 dB. It is a
gain, never a rewrite — `n` again puts the level back to unity, and `u`
undoes either throw. A very quiet take can want more than the +12 dB the
level control has, and the flash says how far short it landed.

**Notes (writing)** — Open the piano roll. `h`/`l` walk columns, `j`/`k`
change pitch, and `n` writes a note at the cursor (`n` again erases it).
On an empty track the first note conjures its clip automatically. On the
sequencer grid, `n` toggles steps the same way.

**Octaves** — In the piano roll, `{`/`}` move the cursor a whole octave;
`[`/`]` snap it to the nearest pitch above/below that already has a note.

**Open / save** — `Space+S` opens a **list** of your projects folder with a
name line under it: type a name like `myjam`, `Enter`, and phosphor adds
`.phos` and writes it into the folder on the screen. `Ctrl+S` then saves that
same file instantly, with no list and no question. `Space+O` opens the same
list to read from — `j`/`k` to your project, `Enter` opens it; type letters
to narrow a long list, `h` walks up a folder, `Esc` closes. `/` inside either
list swaps it for a typed path, for a file kept somewhere else. It is one
folder for both, wherever you started phosphor from. See
[Where files live](#where-files-live).

**Panic** — `Space+!` from anywhere: all sound stops immediately.

**Phrases** — A take kept as notes instead of audio, replayed through one
instrument. Open the pad map, press `i` and pick an instrument, then `p`
until the banner reads `take: phrase`. `r` arms, play, `r` again: the notes
land as a `phr` row in the sound list, four to a pad, one `u` deep. The
sampler has **one** child instrument for all of them — landing a phrase
points it at what you just played, and a phrase from a different instrument
replaces it for every phrase on the kit, which the flash says out loud. A
phrase's controls are `vel`, `mute` and `keytrk` and nothing else; `[`/`]`,
`1`–`8`, `m` and `d` reach its row the same as any other. See
[Phrases](#phrases--the-performance-instead-of-the-audio).

**Play / stop** — `Space` twice toggles play, from anywhere the menu opens
(the same as `Space+P`); `Space+0` stops and returns the
playhead to bar 1.

**Play the computer keyboard** — `Ctrl+K` from anywhere: the letters play
the selected instrument track, `a` is middle C. `z`/`x` octave, `c`/`v`
velocity, `Backspace` undoes, `Esc` leaves. See
[Play your computer keyboard](#play-your-computer-keyboard--ctrlk).

**Playground (launch loops, mix A to B)** — `Space+X` from anywhere, or
click `playground` at the top left. `a` adds a circle (a wav, an mp3 or a
song clip), `Enter` or a click launches it, `m` mixes deck A into deck B,
`e` plays a circle in your headphones, `x` stops, `Esc` goes back to the
song while the decks play on. Full section:
[The playground](#the-playground--launch-loops-mix-two-decks-spacex).

**Plugins (CLAP, VST3)** — An instrument: `Space` then small `a`, the **Plugins**
family, `Enter`. An effect: select the track, `h`/`l` to its `fx`
cell, `Enter`, `j`/`k` to the last row, **plugins**, `Enter`. Type to narrow
the list, `Enter` picks; **rescan** at the bottom looks again. Its panel is the
same keys as any instrument's or effect's. See
[Plugins](#plugins--clap-and-vst3).

**Presets** — Select an instrument track, `Space` then small `w` (or `w` on its
panel): its preset browser opens. `j`/`k` rows, `Enter` on a preset loads it,
`Enter` on the save row names and saves the current panel, `/` finds, `n`
renames, `*` stars, `d` deletes (confirmed), `Esc` closes. `W` on the panel
saves without the window. See
[Presets and favourites](#presets-and-favourites--your-sounds-in-every-song-w--spacef).

**Favourites** — `*` on an instrument's panel stars the sound it is; `Space`
then capital `F` lists every star of every instrument. `Enter` loads one onto
the track (or adds a track when it is another instrument's), `a` always adds a
track, `d` takes it off (confirmed).

**Programs and banks (factory sounds)** — Select an instrument track,
`Space+3`, `Tab` to `[inst]`, `k` up to the program. `h`/`l` step the
programs of this bank and come round inside it; `H`/`L` step the bank and
keep the program number. On the Junos, Jupiter-8, Phosphor Synth and CS-80
the bank shows over the patch: `k` once more is the bank, where `h`/`l`
change it. Right-click either for a menu. See
[Programs and banks](#programs-and-banks).

**Progressions** — Open the chord device's panel (see Chord device), press
`e`: the progression editor opens. `j`/`k` picks a chord row, `Tab` the
column (root / quality / bass), `h`/`l` turns it. `a` adds a chord, `d`
removes one, `r` arms learn — play any chord on your controller, lift, and
that exact voicing lands in the row. `[`/`]` browse your saved library,
`n` names the progression, `s` saves it, `Enter` loads it into the device,
`Esc` closes.

**Quantize** — Open the piano roll on the clip, highlight the notes (or
none, for the whole clip) and press `Q`; or `Space+Q` for the card: `j`/`k`
between grid, swing, strength (0–100%) and ends, `h`/`l` adjusts (`H`/`L`
by more), `Enter` keeps it from any row, `Esc` puts the notes back. To
quantize *as you record*, set record quantize in the `[settings]` tab. See
[Note tools](#note-tools--quantize-swing-groove-legato-strum-q--).

**Swing / groove** — In the piano roll, `;`: swing on 1/16 or 1/8 and a
push in milliseconds, played by the clip without moving its notes; `c` in
the card writes it in.

**Quit** — `q` in the tracks or transport pane, or `Ctrl+C` where there is
nothing to copy: it asks `Quit Phosphor?  y/n`. With changes since the song
was saved or opened both ask `Unsaved changes — quit anyway?  y/n` instead;
a second `Ctrl+C` at either question is yes.

**Razor (cut clips with the mouse or the keys)** — On the tracks pane press
`t`, or click the `✂` left of the bar numbers: `-- RAZOR --`. Click a clip
to cut it where the line under the pointer is; or `h`/`l` walk the red cut
line a grid step (`H`/`L` a bar, `j`/`k` another track) and `Enter` cuts.
`Esc`, `t` or the `✂` again ends it. Full section:
[Cutting clips](#cutting-clips--the-razor-s-t).

**Record** — Arm a track (see Arm), press `Space+R` to arm the transport,
then `Space+P` to roll — with a count-in first if you set one. `R` on a
selected track starts loop-recording; `R` while already playing punches in
right there, no rewind. `Space+1` → the `take` element chooses overdub
(each pass layers) or re-record (the loop range clears first). While
recording, `u` scraps the pass under your fingers and the loop keeps
rolling.

**Record one bar only (the punch)** — Put the loop brace on the bars to
fix (`Space` then small `l`), then `Space` `|` (or `Enter` on the transport's `punch`
cell) turns the punch on with a bar of pre-roll. `R` starts the song a bar
early and records only inside the brace. See
[Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-).

**Record the set (the playground)** — `b` in the playground records what
the room hears to a wav in the export folder; `b` again stops and keeps it.

**Redo** — `Ctrl+R`, everywhere (`Ctrl+Y` too).

**Ribbon (CS-80)** — On the CS-80's face (`[inst]`, a face at least 16 rows
tall, as on a 40-row screen), drag along the ribbon above the keys: it bends
from where you press and springs back when you let go. Hold a key there and
drag up to press it harder. A pitch wheel does the ribbon's bend when `bend`
is `RIBBON`; in a small terminal, where the face has no room for the strip,
the pitch wheel is the ribbon, and key pressure comes from a MIDI keyboard
that sends it.

**Rename a track** — Select the track, `h`/`l` to its label cell, press
`n`, type the name (8 characters max), `Enter`.

**Right-click menu** — Right-click a clip, a selection, an empty stretch of
lane, a track's name or the bar numbers (on a Mac, `Ctrl`+click too): a
menu of what you can do there, each item with its key. From the keys, `?` on the tracks pane opens it for whatever the cursor
is on (`Space` `?` from anywhere). See
[Right-click menu](#right-click-menu--what-you-can-do-here-).

**Returns (add, name, delete)** — On a return's row (lettered **A**, **B**
… under your tracks) or the master's: `a` adds a return with its effect
menu open, `n` names it, `d` deletes it (asking; `u` brings it back with
its sends). Eight at most. `Space` then small `a` → **Tracks** → **Return track** adds
one from anywhere.

**Resample (record an instrument onto a pad)** — Open the pad map, stand on
the pad you want, press `i`, `j`/`k` to an instrument, `Enter`. The track now
plays that instrument instead of the sampler, through its own effects and
fader, and your keys are a performance. `r` arms, you play, `r` lands the
take on the pad — named, selected, one `u` away. Stopped, the take starts on
your first note and rings out to silence; rolling (`Space+P`), it is cut to
whole bars so it loops. Playing one pitch teaches the pad its root. `Tab`
takes you off the map to `[inst]`, which while the mode is on is that
instrument's own panel — patch selector and all — so the sound you record is
the sound you dialled, and the pad keeps the panel you dialled it on. `i`
changes the instrument, `Esc` ends a running take and `Esc` again puts the
sampler back with its kit — saying `i returns to DX7` on the way out, because
that is the moment the pad's memory of the instrument stops being on the
screen anywhere else. It does not stay off it for long: the pad panel carries
a `◎ source: DX7 · i records more` line from then on, the filled-pad list
marks the pad with `◎`, and `i` reopens titled `source for C4 · now: dx7`
with the remembered row marked. A take becomes a file the next time you save
— into `<session>.samples/`, which is the first row of the `a` list from then
on, so a take is reachable from any other pad in one `Enter`.

**Search (every action and key)** — `Space` then `/`, and type: the menu
lists the actions and the keys from help that match. `Enter` runs an action
or opens the help card for a key.

**Send to a reverb or delay** — Select the track, `h`/`l` to its send
cells (the third line: pan, send **A**, send **B**), `Enter`, then `h`/`l`
1% or `H`/`L` 10% — or type the amount, `35` for 35%. Double-click a send
to type it; drag it to turn it.

**Sections (song parts)** — `Space+T`, `k` to the sections row, `a` on a bar
names a section there. `J`/`K` move it with its music, `Enter` loops it,
`y`/`p` copy and stamp it, `n` renames, `d` deletes. See
[Arranging](#arranging--sections-groups-freeze).

**Sample from your browser (record the computer)** — On an audio track's
header, `Enter` on the input cell until it reads `sys`; on a Mac `o` there
picks one app. `R` records what the computer plays, `R` stops, and `C` on
the clip chops it onto a new sampler track. Full section:
[Sample from your browser](#sample-from-your-browser--record-what-the-computer-plays).

**Sampler** — `Space` then small `a`, the **Samplers** family, *Sampler*: the track arrives with its pad
map open and the keyboard drawn across it, eighty-eight pads, one per key.
`h`/`l` walk the bed and `H`/`L` an octave — or play a key and the caret goes
there. `a` opens a list of your samples folder and puts the WAV you choose on
the pad under the caret (`/` types a path instead), `t` trims it, `c`
chops it across the keys, `i`
records it off another instrument, `n` normalizes it, `d` removes it. `j`/`k`
picks a control — trigger, polyphony, choke group, pitch, ADSR, level, pan,
root, keytracking, then the selected sound's own six — `Enter` holds it,
`h`/`l` turns it, `H`/`L` strides, `Esc` lets go. Holding is the only time
`h`/`l` stop walking the keyboard. `K` turns the same bed into zones (see
Zones). Full section: [Sampler](#sampler--a-sound-on-every-key).

**Scale snap** — Set the song's key (see Key), then a track's follow cell
to **scale**: its notes land in the key.

**Scope (vectorscope and spectrum)** — `Space+=` from anywhere: the mix
as it leaves, in the clip view's place, with CORR, WIDTH and BAL on its top
line. `Space+=` again closes it. See
[Motion](#motion--the-screen-moves-with-the-music-space).

**Sequencer** — `Space` then small `a`, the **Tracks** family, *Step sequencer*: it arrives with its
grid open. On the grid `j`/`k`/`h`/`l` move, `n` writes a step, `a`
accents it, `x` clears it, `[`/`]` jump rows, and `y`/`p` copy one step
with its chord, gate and accent to another spot. `j` below the grid
reaches the panels: the step's pitch/chord/voicing/gate, the lane's sound,
the pattern's length/rate/swing — `h`/`l` between knobs, `Enter` holds
one. On the slots row, `h`/`l` picks one of eight patterns, `Enter` queues
it, `c` chains it (`c` again for ×2), `C` clears the chain, and `y`/`p`
copy a whole pattern — onto another sequencer track too. `t` runs/stops,
`r` step-records from your controller (`.` writes a rest, `_` ties), `b`
bounces the pattern to a clip, `X` clears the pattern.

**Sidechain (duck the bass with the kick)** — Put a compressor on the
track (see Add an effect), `j` down its panel to **source** and press
`Enter` (or click it): pick a track, or one pad of a drum kit or sampler —
**Drums · kick**. `h`/`l` steps the same list. **listen** plays the source
alone. See [Sidechain](#sidechain--another-sound-ducks-this-one).

**Solo** — `s`, on a selected track or a sequencer lane. Solo is for
listening, like arm and the click: it is not on the undo stack, so `u`
never un-solos. Mute is part of the mix and undoes like any other change.

**Split a clip** — Put the playhead where you want the cut, select the
track, `h`/`l` to the clip and press `S` (capital S): it splits there, to
the nearest sixteenth. The right half is selected, so the next `S` keeps
going. See Razor for cutting with the mouse.

**Stems (every track as its own file)** — `Space` then small `b`, `j` to `files`, `l`
to **stems**, `j` down to **▶ export** and `Enter`: a new `<song> stems/`
folder with a file for each track, group and return you can hear, and
`Master.wav`. Full section: [Stems](#stems--every-track-as-its-own-file).

**Tempo** — `+`/`-` from anywhere. Or `Space+1`, `Enter` on the BPM
element, `h`/`l` to walk it, `Esc` to release. With tempo changes in the
song, `+`/`-` move the one under the playhead.

**Tempo changes and ramps** — `Space+T` opens the ruler. `h`/`l` to the
bar, `a`, type the tempo, `Enter`. At bar 1 that's the whole song's tempo;
at a later bar it changes from there and the bars before stay. `r` makes
the tempo ramp to the next change. Full section: [the ruler](#tempo-changes-and-time-signatures--the-ruler).

**Theme** — `Space+V` cycles the color theme.

**Time-stretch (loops follow the tempo)** — Load a loop onto a sampler pad
(`a`): it learns its tempo and follows the song's. Open the pad map, `j`/`k`
to the sound's `sync` (off · beats · smooth · repitch) or `bpm`, `Enter` to
hold it, `h`/`l` to change it — on `bpm`, `H`/`L` halve or double, a digit
types it. On a locked audio clip: `w` sync, `<`/`>` its tempo, `{`/`}`
half/double. Full section:
[Time-stretch](#time-stretch--loops-follow-the-tempo).

**Time signature** — `Space+T` opens the ruler, `j` to the time sig row,
`h`/`l` to the bar, `a`, type `7/8` (or `3/4`, `3 4`, `6/8`…), `Enter`. At
bar 1 it's the whole song's; at a later bar it starts there. The bars
after it redraw and renumber, and the metronome follows.

**Trim a sound (sampler)** — Open the pad map, `[`/`]` to the sound you mean,
press `t`. The file is drawn as a waveform with the part that plays lit:
`h`/`l` move the start, `H`/`L` move the end, and `j`/`k` walk how far one
press moves — bar, beat, 1/16, 10 ms, 1 ms, one sample. Every start nudge
plays the region from its new start. `w` hugs the sound — both markers onto
the audible part, by the rule a fresh take is already trimmed by, which is
the fast way off a take that opens or ends on dead air. `z` toggles the
zero-crossing snap, `r` plays it backwards, `t` loops it while you work,
`Esc` goes back. The audio is never rewritten, and a whole run of nudges is
one press of `u` — as is a hug, which `u` takes back whole. You do not need
the strip to see what a pad is holding: the pad panel draws the same waveform
three rows tall under the controls.

**Undo** — `u` (or `Ctrl+Z`), for everything: notes, knobs, effects, takes, cuts,
stamps, pads and zones. A sweep of one knob folds into a single step. While recording,
`u` scraps the in-flight pass first, then peels committed takes
newest-first. `Space+Z` lists every step to go back to any of them.

**Velocity** — Notes draw brighter the harder they were hit, so dynamics
are visible at a glance. In the piano roll, `,`/`.` make the note under
the cursor (or the highlighted notes) softer or louder, `<`/`>` in bigger
steps. Press `A` for the velocity lane under the notes: a stem per note,
as tall as it is loud. `k`/`j` move the column's notes (or the highlight)
up and down, `r` ramps the highlight, `d` puts them back to the default.
Click a column of the lane to set it, or drag across to draw a line.
Edit mode's `,`/`.` work too. The velocity new notes get is in the
`[settings]` tab. For how *often* a note plays rather than how hard, see
Chance. Full section: [Velocity lane](#velocity-lane--how-hard-each-note-plays).

**Versions** — `Space+U`: copies of the song kept on their own — every
5 minutes of changes, each save's old file, before a plugin loads, and
whatever "quit anyway" let go. `Enter` on one goes back to it, keeping now
as well. Full section: [Saved versions](#saved-versions--spaceu).

**Volume (the fader)** — Select the track, `h`/`l` to its fader, `Enter`
to hold it: `h`/`l` move it 1 dB, `H`/`L` 6 dB (a big move stops at 0 dB on
the way past), `Esc` lets go. The send buses and the master have one too:
a bus's sets its return level, the master's the whole song's.

**Vintage sampler (the 12-bit sound)** — Select the track, `h`/`l` to its
`fx` cell, `Enter`, `j`/`k` to *vintage sampler 1*, `Enter`. `Enter` on
its slot opens the knobs: `bw` down for grit, `input` up for crunch. Full
section: [Vintage Sampler 1](#vintage-sampler-1--the-12-bit-sampler-sound).

**Chorus, flanger, doubler** — Select the track, `h`/`l` to its `fx` cell,
`Enter`, `j`/`k` to *time processor 1*, `Enter`. `Enter` on its slot opens
the knobs; `h`/`l` on the top row steps through fourteen sounds. Full
section: [Time Processor 1](#time-processor-1--chorus-flanger-doubler).

**Pitch a track up or down** — Select the track, `h`/`l` to its `fx` cell,
`Enter`, `j`/`k` to *pitch shifter 1*, `Enter`. `Enter` on its slot opens
the panel; `j`/`k` to `semi`, `h`/`l` a semitone at a time. Full section:
[Pitch Shifter 1](#pitch-shifter-1--move-a-track-or-the-whole-mix-up-or-down).

**Make the song loud (limiter)** — `Space+2`, `j` down to the master,
`Enter`, `l` to `fx`, `Enter`, `a`, `j`/`k` to *limiter*, `Enter`, then
`Enter` on its slot. `h`/`l` pushes the `gain`; `A` aims the song at
−14 LUFS; the last row, `listen`, hears it at matched loudness or only what
it takes. Full section:
[Limiter](#limiter--make-a-track-or-the-whole-song-loud-without-going-over).

**Make the synth talk (vocoder)** — Select a synth track, `h`/`l` to its
`fx` cell, `Enter`, `j`/`k` to *vocoder*, `Enter`, and `y` when it asks to
add a voice track. Put on headphones, sing into input 1 and play. Full
section: [Vocoder](#vocoder--plug-in-a-mic-and-make-the-synth-talk).

**Wavetables of your own** — Select the Wavetable's track, `Space+3`, `Tab`
until `[inst]`, `v` for the panel, `]` to an oscillator's page. `i` imports
a table file (`.wav`, `.wt`, `.mp3`), `w` writes the table to your library,
`e` edits it wave by wave: `Enter` holds a wave to draw on, `a`/`d` add and
delete waves, `f` fills between them. See [The Wavetable](#the-wavetable).

**Wingman (see the chords' keys while you play)** — Select the track you
play, open `[trk fx]`, `a`, pick `wingman · midi`. The roll's keys light
the notes another track is sounding, and the roll's top row names its
chord and the next one. `Enter` on it, `h`/`l` picks the track to follow.
See [Wingman](#wingman-see-another-tracks-keys-while-you-play).

**Yank** — `y` lifts, everywhere: a clip, a whole arrangement (from the
label cell), highlighted piano-roll notes, a sequencer step or pattern,
the loop section. `p` puts it down; wherever two flavors exist, lowercase
`p` replaces and capital `P` layers.

**Zones (a sampler across the keyboard)** — Open the pad map and press `K`:
the bed stops being one sound per key and becomes zones, a stretch of keys
playing one sound transposed from a root. The bar reads `-- KEYS --`. `w`
throws a zone across the whole bed, `o` across the octave the caret is in,
and `a` then picks a sound for it out of the list — a file name ending in a note
(`Piano_C4.wav`, `kick_A#1.wav`; middle C is C4) sets the root on the way in, and `R` learns
it instead from the next key you play. `s` splits the zone at the caret, so a
keyboard can be several samples wide; the left half keeps its root, the right
is rooted at its own first key. To resize one, `Enter` on the `span` control
at the top of the panel, then `h`/`l` for the low edge and `H`/`L` for the
high. `D` takes a zone off the bed after a y/n, and `u` brings it back with
its audio. `K` again returns to pads — neither bed destroys the other, and a
session keeps both. Full section:
[Sampler](#sampler--a-sound-on-every-key).

**Zoom** — The lanes: `z` closer, `Z` further out (in the tracks pane).
The piano roll: `z` / `Z` the same way, `w` the whole clip or the
highlight and back, `Ctrl`+wheel or `Alt`+wheel, or the wheel over the
strip at the top.
See [Long clips](#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

---

## Controls

### Global

| Key | Action |
|-----|--------|
| `Space` | Open command menu |
| `Ctrl+C` | Copy, as `y` does there — with nothing to copy it asks to quit (`y`/`n`; a second `Ctrl+C` is yes). `q` quits too, in the tracks or transport pane |
| `Ctrl+X` / `Ctrl+V` | Cut (copy, then that spot's delete) / paste, as `p` does |
| `Ctrl+S` | Save — straight back to the open file; on a new session it opens the save picker |
| `u` / `Ctrl+Z` | Undo last action (not while typing a name or a search, where it is a letter) |
| `Ctrl+R` / `Ctrl+Y` | Redo |
| `Ctrl+K` | Play the computer keyboard; `Ctrl+K` or `Esc` again leaves |
| `Tab` | Cycle between panes / tabs |
| `Esc` | Back / close menu / clear highlights |
| `'` then `1-9` | Jump to that song section (at the next bar while playing) · `'` `0` is the tenth |

### Space Menu

| Key | Action |
|-----|--------|
| `Space` `1` | Focus transport |
| `Space` `2` | Focus tracks |
| `Space` `3` | Focus clip view |
| `Space` `4` | The mixer: every strip side by side — EQ, sends, pan, faders, meters (again, or `Esc`, goes back) |
| `Space` `Space` | Play / pause, the same as `Space` `p` (`Esc` closes the menu) |
| `Space` `/` | Search every action and every key in help: type, `↑`/`↓` (or `Ctrl+J`/`K`) to pick, `Enter` runs it or opens its help card, `Backspace` on nothing goes back, `Esc` clears and then closes |
| `Space` `p` | Play / pause |
| `Space` `0` | Stop and return to bar 1 |
| `Space` `r` | Toggle recording |
| `Space` `R` | Automation: every lane you overrode by turning its knob plays again (capital R); see [Automation lanes](#automation-lanes--knobs-moving-over-the-song-a) |
| `Space` then capital `A` | Write automation on or off: knob moves record into their lanes while the song plays (the transport's `write` cell; a small `a` adds a track); see [Recording knob moves](#recording-knob-moves-space-then-capital-a) |
| `Space` then capital `W` | Automation write mode: touch or latch (a small `w` is presets) |
| `Space` `K` | Keep what you just played — a clip of it on the track you played; see [Keep what you just played](#keep-what-you-just-played-spacek) |
| `Space` `l` | Edit loop region |
| `Space` `m` | Toggle metronome |
| `Space` `C` | Count-in — off, 1, 2 or 4 bars of click before recording; see [Count-in](#count-in--a-bar-of-click-before-you-record-spacec) |
| `Space` `\|` | Punch — record only inside the loop brace, with 1, 2 or no bars of pre-roll before it; see [Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-) |
| `Space` `!` | Panic — kill all sound |
| `Space` `a` | Add a track — the add browser: families (recent, favourites, synths, drum kits, samplers, plugins, audio track · sequencer · external synth · group), `l` for an instrument's patches, `/` searches every patch name, `Enter` adds after the track you are on; see [Adding a track](#adding-a-track--space-then-small-a) |
| `Space` `s` | Save project — the save picker: the folder listed, a name line to type into |
| `Space` `o` | Open project — a list of that same folder; `/` types a path instead. A `.mid` there opens as a new song. Asks first if the open song has unsaved changes |
| `Space` `i` | Import — a `.wav` or `.mp3` as a clip on an audio track, or a `.mid` file's tracks into the song; see [Import a WAV or MP3](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i) and [MIDI files](#midi-files--bring-a-song-in-send-one-out) |
| `Space` `d` | Delete selected track/clip (with confirmation) |
| `Space` `e` | Enter edit mode (note-level piano roll editing) |
| `Space` `;` | The groove card for the clip in the piano roll: swing and push, played without moving the notes |
| `Space` `q` | The quantize card for the highlight or the clip — see [Note tools](#note-tools--quantize-swing-groove-legato-strum-q--) |
| `Space` `w` | Instrument presets — save / load / find / rename / delete, for every song on this computer (`w` on the panel too); see [Presets and favourites](#presets-and-favourites--your-sounds-in-every-song-w--spacef) |
| `Space` then capital `F` | Favourites — every starred sound of every instrument; `Enter` loads one, `a` adds a track with it (a small `f` is the practice room) |
| `Space` then capital `L` | The library — search every sound as you type: patches, presets, kits, effect sounds, plugins; `Enter` loads, `Ctrl+T` adds a track, `*` stars, `Tab` narrows (a small `l` is the loop); see [The library](#the-library--search-every-sound-space-then-capital-l) |
| `Space`, then `Enter` on **bounce** | Bounce the track you're on to audio on a new track, the original muted — the same as `b` on its row. It has no letter after `Space`, so a slip on the way to export can't bounce; see [Bounce](#bounce--a-track-to-audio) |
| `Space` `v` | Cycle color theme |
| `Space` `M` | Mouse on or off (capital M), remembered; see [Using the mouse](#using-the-mouse--click-what-youd-press) |
| `Space` `*` | Motion — off, calm or full: sparks, glow and the SOUNDING readout while the song plays, remembered; see [Motion](#motion--the-screen-moves-with-the-music-space) |
| `Space` `=` | The scope — the mix as a vectorscope and a spectrum, in the clip view's place; `Esc` or `Space` `=` again closes it; see [Motion](#motion--the-screen-moves-with-the-music-space) |
| `Space` `f` | Fingers — the practice room; see [Fingers](#fingers--the-practice-room) |
| `Space` `x` | The playground — circles to launch, two decks to mix; `Space` `x` again goes back; see [The playground](#the-playground--launch-loops-mix-two-decks-spacex) |
| `Ctrl+K` | Keys — play the computer keyboard (a row of the menu, and works with it open); see [Play your computer keyboard](#play-your-computer-keyboard--ctrlk) |
| `Space` `c` | MIDI map — what your controller's knobs and pads do; see [MIDI learn](#teaching-it-your-knobs-and-pads--midi-learn-m) |
| `Space` `b` (small b) | Export — the song as a WAV, MP3 or MIDI file; see [Export](#export--the-song-as-a-file) |
| `Space` `g` | Audio & MIDI setup — input, output (`Enter` on either, or `i` / `O`, chooses the device), latency and its nudge, test tone; `Tab` for the MIDI tab, where the MIDI clock goes; see [Choose your input and output](#choose-your-input-and-output-a-mic-on-your-interface), [Audio tracks](#audio-tracks--record-a-voice-a-guitar-a-mic) and [MIDI clock](#midi-clock--drum-machines-in-time) |
| `Space` `t` | The ruler — song sections, tempo changes, time signatures and chords; see [the ruler](#tempo-changes-and-time-signatures--the-ruler) and [Arranging](#arranging--sections-groups-freeze) |
| `Space` `#` | Snap on or off for clips on the lanes, as `#` on the tracks pane; see [Snap](#snap--clips-on-the-grid-or-free-) |
| `Space` `` ` `` | Grid — the list of grids clips snap to on the lanes: auto, bar, 1/2, beat, 1/8, 1/16, 1/32, 1/4T, 1/8T, 1/16T; see [Snap](#snap--clips-on-the-grid-or-free-) |
| `Space` `?` | Actions — the right-click menu for the clip or track the cursor is on; see [Right-click menu](#right-click-menu--what-you-can-do-here-) |
| `Space` `u` | Saved versions — the song as it was, kept on its own; `Enter` goes back to one; see [Saved versions](#saved-versions--spaceu) |
| `Space` `z` | Undo history — every step, newest first; `Enter` moves the song to one; see [Undo history](#undo-history--spacez) |
| `Space` `h` | Open help — a topic for every part of the program, `Enter` opens one as a reference card, `j`/`k` scrolls it |

### Preset Browser (Space then small w, or `w` on an instrument's panel)

| Key | Action |
|-----|--------|
| `j` / `k` | Navigate rows |
| `Enter` on the top row | Name and save the current panel |
| `Enter` on a preset | Load it into the track |
| `/` | Find a preset by name as you type; `Esc` gives the whole list back |
| `*` | Star the preset, or take its star off (a click on its star too) |
| `n` | Rename it — its star follows |
| `d` | Delete the selected preset (`y`/`n`) |
| `W` (on the panel) | Save without the window: over the preset the track plays (it asks), or under a new name |
| `Enter` on `[ save pads as a drum kit ]` | On a sampler: name and save its pads as a drum kit |
| `Enter` on a drum kit | On a sampler: open the kit on the pads to edit it |
| `d` on a drum kit | Delete the kit (`y`/`n`) |
| `Esc` | Close the browser |

Every instrument has its own bank, including the drum rack — the 35 controls behind
a kit are exactly what a factory table cannot hold. A preset is the whole parameter
block as it stands, including the factory patch it was dialled in from, so loading
one puts the panel back exactly where it was.

Names are slots: saving under a name the bank already holds rewrites that preset,
after a confirmation, rather than adding a second row you cannot tell from the first.
Up to 10,000 presets per instrument, listed A to Z, 32 characters per name.

A preset saved for a different instrument, with a different number of controls, or
against an older panel layout is **refused** rather than loaded — a block that does
not fit the panel would produce a plausible sound that is not the one that was saved.
The reason appears in the status bar.

The kit, the patch and the cartridge are stored by which one they are rather than by
where the knob sat, for the same reason a session stores them that way: a knob
position only names a patch while the bank is the size it was when the preset was
written, and a preset that reopens on a different drum machine is the kind of wrong
that looks perfectly reasonable. Presets written before this still load — the knob
position is the only evidence they carry — and the status bar says to check the
patch when one does.

### File Picker — Space+O, Space+I, and `a` on a sampler pad

| Key | Action |
|-----|--------|
| `j` / `k` | Move the cursor — arrows, `Ctrl+N`/`Ctrl+P` and `PgUp`/`PgDn` too |
| `Enter` | A folder: walk into it. A file: open the project (a `.mid` opens as a new song), import the file (Space+I: an audio file as a clip, a MIDI file's tracks), or land the sound |
| `h` | Up one folder (`←` too) — it stops at the top of the filesystem |
| `g` / `G` | Top / bottom of the list |
| *typing* | Narrow the list: letters, digits, space, `.`, `-`, `_` |
| `Backspace` | Widen it again — and on an empty filter, up one folder |
| `/` | Swap the list for a typed path |
| `Esc` | Close, choosing nothing |

One folder at a time, listed: folders first and then files, each half
alphabetical whatever case it was typed in, with dot-prefixed names skipped.
Files are filtered by what the picker is for — `.phos` for projects, `.wav`
for sounds, `.wav`, `.mp3` and `.mid` for importing, either case — and
**folders are always shown**, so you can walk
from where it opened to wherever you actually keep things.

`j` and `k` are the way down a list and also letters in a filename, and it
cannot be both at once: while nothing has been typed they walk the list, and
from the first letter typed they are letters and the arrows move the cursor.
The footer at the bottom of the box says which of the two it is in.

On a sampler, this session's own takes folder — `<session>.samples/` — is the
first row of the list whenever it exists, so a recording made ten minutes ago
is one `Enter` away rather than a walk out of the samples folder.

It does not search, it does not recurse, and selecting a row plays nothing.
An empty folder says what to do about it rather than showing an empty box,
and a folder that cannot be read says that instead of looking empty.

Whichever picker you were in last, the next one opens on the folder you left
it in — so a Save As after an Open starts where you just were. The first one
of a run opens on Phosphor's own folder for it: `<app dir>/sessions` for
songs and MIDI files, `<app dir>/samples` for sounds.

### Save Picker — Space+S, and the first Ctrl+S

The same list, with a name line:

```
┌ save project ────────────────────────────────────────────────┐
│ /Users/you/.phosphor/sessions                                │  ← the folder it will write into
│ ▶ ideas/                                                     │  ← folders, to walk into
│   neon_causeway.phos                                         │  ← what is already here, dim
│   name myjam█.phos                                           │  ← what you are typing
│   ↑↓ move  enter save  bksp edit  / path  esc cancel         │
└──────────────────────────────────────────────────────────────┘
```

| Key | Action |
|-----|--------|
| *typing* | The **name**, not a filter — every letter, `j` `k` `h` `g` `G` included |
| `Enter` | With a name: save it here. Name empty, on a folder: go in. Name empty, on a project: take **its** name |
| `↑` / `↓` | Move the cursor — `Ctrl+N`/`Ctrl+P` and `PgUp`/`PgDn` too |
| `←` | Up one folder — and so does `Backspace` on an empty name |
| `Backspace` | Take back a character of the name |
| `/` | Swap the list for a typed path, carrying whatever you had typed |
| `Esc` | Cancel the save — nothing is written |

The file goes into **the folder on the screen**. Walk into `ideas/` and the
save lands in `ideas/`; the header is not decoration. With a song open, the
list starts in that song's own folder, beside the file its name means — even
after Space+I walked to a folder of sounds.

`.phos` is added for you and shown dim after the cursor, so what you type
lands in front of it. Type `myjam`, get `myjam.phos`.

Every letter is part of the name here, including the five that walk the open
picker's list. That is the one place the two lists differ, and it is
deliberate: a name is typed from nothing, so if `j` belonged to the list no
song could be called `jam` — and `ghost_take` would send `g` to the top of
the list, `h` a folder upwards, and save `ost_take` somewhere you never
chose. The arrows walk instead, and the footer says so from the first frame.

**Saving over something.** `Enter` on a project already in the list takes its
*name* into the name line — one press, nothing written. A second `Enter` asks
`Overwrite neon_causeway.phos?  y/n`: `y` writes it, `n` gives you back the
list with the name still there, so one more character makes it a new file.
The same question comes up for a name you typed that happens to match.

**When it will not go.** A folder that refuses the write says so on the
bottom bar and the picker stays open with your name intact — walk somewhere
else and press `Enter` again. `Enter` with no name and nothing under the
cursor says `type a name · or enter on a folder to go in`. A `/` or `\`
typed into the name is refused in words: names are names here, and `/` is the
road for a whole path.

### Step Sequencer (a track type — drives any instrument)

A pattern sequencer in the TR/Elektron lineage. It makes no sound of its own:
it drives a **child instrument** — the drum rack by default, or any other
instrument in the rack, the sampler included — and it is sample-locked to the
transport, so a pattern step and a
clip note on the same beat land on the same sample.

**First beat in thirty seconds:**

1. `Space` `a` → the **Tracks** family → **Step sequencer** → `Enter`. You land on the grid.
2. `n` writes a hit. `h`/`l` move along the steps. Write a few.
3. `j`/`k` move between the rows — the kit's sounds (`BD` `SD` `CH`…), or a
   synth's eight voices. Write a hat line against the kick.
4. `t` — it plays. A light chases across every row and wraps.
5. `Space` `0` stops and returns to bar 1.

**The screen:**

```
 ▶ step 7 of 16  slot A · Drum Rack        ← what the machine is doing
     1  2  3  4   5  6  7  8   9 10 …      ← step ruler, grouped by beat
 BD ▓▓ ░░ ░░ ░░  ▓▓ ░░ ░░ ░░  ▓▓ ░░       ← one row per sound; ▓▓ hit,
▸SD ░░ ░░ ░░ ░░  ██ ░░ ░░ ░░  ░░ ░░          ██ accent, ▸ = row being written
 CH ░░ ░░ ▓▓ ░░  ░░ ░░ ▓▓ ░░  ░░ ░░
lane SD   sound ◑ SD 38  mute ○ off …      ← the row's own controls
pattern   child ○ Drum Rack  steps ◑ 16 …  ← the pattern's controls
  slots  ▶A  B  C  D  E  F  G  H  chain —  ← eight patterns, queue, chain
```

`j`/`k` walk down the rows and keep going into the panels below — lane,
pattern, slots — and `k` walks back up. `h`/`l` move along whatever row you
are on. `n` writes a step; `Enter` **opens** whatever the cursor is standing
on — the row's panel on a kit, the step's panel on a synth — and `Enter`
again **holds** the knob under it (like the volume fader): while held,
`h`/`l` adjust it, `H`/`L` take bigger strides, `Esc` lets go.

**Changing which sounds the rows play.** The eight rows start as kick, snare,
hats, clap and toms, but every kit has more — rimshot, crash, ride, cowbell,
percussion. Walk `j` down to the **lane** panel, `Enter` on the `sound` knob,
then `h`/`l` step through every sound in the kit one at a time (`H`/`L` jump
an octave of notes at once). The row's name follows the sound — `BD` becomes
`RS`, `CR`, `RD`, `CB`… (a sound with no short name shows its note number).
`Esc` releases. The pattern keeps playing while you do this.

**The rows follow the kit.** Each kit says which of its sounds is the kick,
the snare, the hats and so on, so when you turn the drum rack's `kit` knob
the rows move to the new kit's kick, snare and hats, and your steps go with
them. A kit with no toms (Basement Twelve, Platinum Era, Lo-Fi) fills
those rows with its second kick, second snare and pedal hat instead: `B2`
`S2` `PH`.
On Platinum Backline the kick row is an 808, the hats are shakers, the
clap is a snap, and the snare row, with no snare to play, takes its second
808 (`B2`).
A row you pointed at a sound the new kit doesn't have stays where it was,
and the status line tells you. A row you point at the second kick, second
snare or pedal hat can come back as a tom when you switch kits and back —
`u` undoes the kit change and the rows together. Songs you saved open
exactly as they were. Exporting a MIDI file writes these sounds on the
usual General MIDI drum notes, so the file plays the right drums in other
programs.

**Sequencing a synth instead of drums.** Walk `j` to the **pattern** panel.
Its first knob is `child` — the instrument this sequencer drives. `Enter`,
then `h`/`l` cycle through everything in the rack: the DX7, the Jupiter-8,
the Prophet-6, the Phatty, all of them. (The **Sampler** is in the list too,
but a kit belongs to a track that *is* a sampler: as a sequencer's child it
arrives with eighty-eight empty pads, no `[pads]` tab and only its two
globals, and both the flash and the `[inst]` panel say so. Give the sampler a
track of its own and play it from the piano roll or your controller.) The
rows become eight voices —
`L1` through `L8` — and the panel above the pattern row becomes the **step**
panel:

- `pitch` — what the step plays. `h`/`l` walk semitones, `H`/`L` jump
  octaves. With a **mode** active (see below) `h`/`l` walk scale degrees
  instead, and the readout shows both: `iii·E4`.
- `chord` — from a single note through maj/min/dim/sus/6ths/7ths/quartal
  4ths, plus **diatonic** (the chord quality follows the scale degree).
- `voicing` — close, drop-2, first or second inversion; `root↓` doubles the
  root an octave down.
- `gate` — how long the note holds, up to **TIE**, which holds it into the
  next step (the 303 slide feel).
- `chance` — how often the step plays, 1–100% (a drum row has it too). See
  [Chance](#chance--notes-that-sometimes-play).

The readout line under the step panel always names what the step will play:
`Cm7 · C4 D#4 G4 A#4`. The child's own panel (patch, cutoff, everything)
stays on the left side of the screen — pick the patch there as usual.

**Layering chords across the rows.** The eight rows are eight independent
voices on the same step, which is how you build a chord the chord table has
no name for: put a `maj7` on `L1`, walk `j` to `L2`, write the same step and
run its pitch up to the ninth — now the step plays a five-note ninth chord.
Each row keeps its own pitch, chord, voicing and gate, and `m`/`s` mute or
solo one of them while the rest keep playing.

**Mode and key** (pattern panel): choose Dorian, Phrygian, Lydian… and a
tonic, and the pitch knob snaps to the scale; chords set to *diatonic* pick
their own quality per degree, so a progression stays in key by itself.

**Accent and feel** (pattern panel): `a` on a step makes it hit at the
`accent` velocity instead of `base`. `swing` delays the off-beats,
MPC-style. `steps` masks rather than deletes — shorten 16 → 8 and the hidden
half comes back when you lengthen again. `rate` runs from quarters to
sixteenth triplets; 12 or 24 steps give 3/4 and shuffle feels.

**Patterns, slots, chains** (slots row): eight patterns per sequencer, `A`
through `H`. `h`/`l` choose one to look at, digits `1`–`8` jump. `Enter`
queues the slot to take over **at the end of the current pattern** — the
header counts it down. `c` chains the slot under the cursor (press again for
×2, ×3…), building an arrangement like `A×4 B×2 A×2`; the chain plays in
order and loops. `C` clears it. `y`/`p` copy a pattern from one slot to
another.

**Bounce** (`b`): compiles the pattern — or the whole chain — into a real
clip on the timeline at the next free bar, and stops the live pattern so
nothing plays twice. The clip is then ordinary: edit it in the piano roll,
undo it with `u`.

**Step record** (`r`): arm it and play your MIDI keyboard — each key writes
its pitch to the step under the cursor and moves on; hold several keys and
the step gets the chord, named in the readout. `.` writes a rest (skips a
step), `_` ties the previous step. `r` again to disarm.

**All keys, in one place:**

| Key | Where | Action |
|-----|-------|--------|
| `h` / `l` | everywhere | Move along steps / knobs / slots; adjust a held knob |
| `j` / `k` | everywhere | Down / up: the rows, then lane, pattern, slots panels |
| `n` | grid | Write / erase the step under the cursor |
| `a` | grid | Accent it |
| `%` | grid / step panel | Chance: the step plays less often, 100 → 90 → 75 → 50 → 25 → 10 → 100 (see [Chance](#chance--notes-that-sometimes-play)) |
| `Enter` | grid | Open the panel for what is under the cursor · panels: hold the knob · slots: queue |
| `H` / `L` | held knob | Big strides (octaves, ±5 swing, ±10 velocity…) |
| `[` / `]` | everywhere | Previous / next sound row, from any depth |
| `x` | everywhere | Clear the step under the cursor |
| `m` / `s` | everywhere | Mute / solo the row being written |
| `<` / `>` | everywhere | Rotate the row being written one step earlier / later, wrapping |
| `hits` / `rot` | lane / step panel | Spread hits evenly over the steps (Euclidean) / rotate the row |
| `t` | everywhere | Play — while stopped it always starts everything; while playing it mutes/unmutes this pattern |
| `r`, `.`, `_` | everywhere | Step record: arm · rest · tie |
| `b` | everywhere | Bounce pattern or chain to a clip |
| `c` / `C` | everywhere | Chain the slot under the cursor (repeat to stack) / clear the chain |
| `y` / `p` | everywhere | Copy / paste a pattern between slots |
| `digits` | grid / slots | Jump to a step / jump to a slot |
| `X` | everywhere | Clear the whole pattern |
| `Esc` | everywhere | Release knob → leave panel → leave the sequencer |
| `Space` `p` | global | Play — a fresh pattern runs from birth, so this alone makes sound |
| `Space` `0` | global | Stop and return to bar 1 |

### Tracks Pane

| Key | Action |
|-----|--------|
| `j` / `k` | Navigate between tracks |
| `Enter` | Select track (shows synth controls) |
| `h` / `l` | Navigate track elements (fx, vol, mute, solo, arm, input on audio tracks or follow on instrument tracks, pan, sends, clips) |
| `m` | Toggle mute |
| `s` | Toggle solo |
| `r` | Toggle record arm |
| `R` | Toggle loop record |
| `1-9` | Jump to clip by number |
| `H` / `L` on a clip | Widen the clip selection to the clip before / after |
| `J` / `K` on a clip | Widen the clip selection to the track below / above (held: move the clips) |
| `#` | Snap on / off for clips — see [Snap](#snap--clips-on-the-grid-or-free-) |
| `` ` `` | The next grid clips snap to: auto, bar, 1/2, beat, 1/8, 1/16, 1/32 and the triplets 1/4T, 1/8T, 1/16T |
| `?` | The right-click menu for what the cursor is on — see [Right-click menu](#right-click-menu--what-you-can-do-here-) |
| `p` on the label | Paste the yanked clip(s) at the playhead |
| `Shift+J` / `Shift+K` | Select a run of tracks |
| `g` | Group the selected tracks (or the one under the cursor) |
| `G` | Ungroup — the tracks stay |
| `f` | Fold / unfold a group's tracks |
| `F` | Freeze the track / unfreeze it |
| `z` / `Z` | Zoom the lanes in / out (1 to 128 bars across) — on an automation lane too |
| `[` / `]` | Scroll the lanes back / forward by half a screen; on an automation lane, the lane's control before / after |
| `A` | Show or hide the track's automation lanes; see [Automation lanes](#automation-lanes--knobs-moving-over-the-song-a) |
| `S` on a clip | Split it at the playhead (to the nearest sixteenth) |
| `t` | Razor mode: `h`/`l` move the cut line, `H`/`L` a bar, `j`/`k` a track, `Enter` or a click cuts, `Esc` ends it (also the `✂` left of the bar numbers) |
| `Enter` on `in1` | Audio tracks: the input it records — in1 → in2 → 1+2 → `sys` (the computer's own sound) |
| `o` on `sys` | Mac: what `sys` records — one app, or all computer audio |
| `C` on an audio clip | Chop what it plays onto a new sampler track under it |
| `Enter` on `fol` | Instrument tracks: follow the chord track — off → scale → chords → voicing |
| `i` | Audio tracks: monitoring on / off |
| `I` | Import a `.wav`, `.mp3` or `.mid` — the Space+I list; an audio file lands at the playhead on this audio track, or a new one below |
| `~` on `vol`, pan or a send | An LFO on it · `~` again shapes it; the cell reads where it is now |

The lanes are a window on the song. They follow what you are doing — the
clip under the cursor, the loop brace, the playhead while playing — so
nothing past bar sixteen is ever out of reach. Each clip shows a small
picture of its notes: low notes low, high notes high, so a bass line, a
chord part and a drum pattern look different before you open them.

### Volume Fader (navigate to `vol` with `h/l`, then `Enter` to lock)

| Key | Action |
|-----|--------|
| `Enter` | Lock the fader |
| `h` / `l` | Down / up by 1 dB |
| `H` / `L` | Down / up by 6 dB, stopping at 0 dB on the way past |
| `Esc` / `Enter` | Release the fader |

The fader reads out in dB relative to unity — `0` at unity, `+6` at the top, `-oo` at
the bottom. New tracks start at `-2`. Unity is not the maximum: there is 6 dB of
makeup gain above it, which is where to reach when a quiet patch needs to sit forward
in a mix.

### Clip Operations (navigate to a clip with `h/l`, then `Enter` to lock)

| Key | Action |
|-----|--------|
| `Enter` | Lock to clip (enables move/stretch controls) |
| `h` / `l` | Move clip left/right a grid step (a beat at the default zoom) |
| `J` / `K` | Move clip to the track below / above |
| `H` / `Shift+Left` | Shrink clip (right edge moves left) |
| `L` / `Shift+Right` | Extend clip (right edge moves right) |
| `Ctrl+H` / `Ctrl+Left` | Extend left edge (start moves left) |
| `Ctrl+L` / `Ctrl+Right` | Trim left edge (start moves right) |
| `y` | Yank (copy) clip |
| `p` | Paste clip after current clip |
| `P` | Paste clip to same position on another track |
| `d` | Duplicate clip (copy + paste next to it) |
| `D` | Linked copy next to it — edit one, every copy changes |
| `Y` | Yank a linked copy — `p` / `P` lays it down |
| `c` | Print this linked copy as a clip of its own (it keeps its notes) |
| `o` | Clip loop on/off — then `L` repeats the start across the clip |
| `S` | Split it at the playhead — the right half stays held |
| `t` | Razor mode (see Tracks Pane) |
| `[` / `]` | Audio clips: the take before / after |
| `j` / `k` | Audio clips: clip gain down / up by 1 dB |
| `C` | Audio clips: chop what it plays onto a new sampler track under it |
| `w` / `W` | Audio clips: sync — follow the tempo by beats, smooth, repitch, or off |
| `<` / `>` | Audio clips: the tempo it was made at, down / up by 1 |
| `{` / `}` | Audio clips: that tempo halved / doubled |
| `0`–`9` | Audio clips: type that tempo |
| `f` | Audio clips: the fades mode — `h`/`l` fade in, `H`/`L` fade out, `j`/`k` shape, `x` crossfade, `Backspace` clear, `Esc` done |
| `F` | Audio clips: a fade to the playhead from the nearer end |
| `Esc` | Unlock clip (back to element navigation) |

Clips never overlap: the clip you move wins. See
[Moving clips over other clips](#moving-clips-over-other-clips). Note
positions keep their place in time when a clip is stretched or trimmed, and
every change reaches the audio thread at once.

### Effects (`[trk fx]` tab and the panel behind a slot)

Six insert slots on every track, every bus and the master. The `[trk fx]` tab
is the chain; `Enter` on a slot opens that effect's panel in the wide pane
beside it. Adding an effect drops it at its canonical place in the chain
(`gate → vocoder → EQ → comp → saturator → vintage sampler → tape → filter → time processor → pitch shifter → delay → reverb → plugins → utility → limiter`) and never moves what
is already there.

| Key | Where | Action |
|-----|-------|--------|
| `j` / `k` | chain | Move between slots |
| `a` | chain | Add an effect · `d` removes one (it asks) |
| `Enter` | chain | Open the slot's panel |
| `b` | chain, panel | Bypass — the slot stays, the effect steps aside |
| `[` / `]` | chain | Move the slot earlier / later |
| `~` | panel | An LFO on the control under the cursor · `~` again shapes it |
| `f` | vocoder panel | Hold: the voice frozen where it is · `f` again lets go |
| `Enter` / `m` / `d` | an LFO's row, under the slots | Open its panel / mute it / remove it (it asks) |

**The EQ, compressor, reverb and delay open on their face** — a big picture
and eight knobs, `j`/`k` to pick, `h`/`l` to turn; `v` swaps to the panels
below (see [Device faces](#device-faces--see-the-sound-eight-knobs-at-a-time-v)).

**The EQ panel.** Eight bands and an output trim: the response curve as tall
as the pane allows, drawn from the filter's own closed-form response at the
engine's sample rate, and a chip per band under it. The curve is the first
thing to go on a short pane — the numbers are what you mix with. The keys
are the same at every width.

| Key | Action |
|-----|--------|
| `j` / `k` | The band before / after, then the trim |
| `h` / `l` | The band's frequency |
| `H` / `L` | The band's frequency an octave at a time |
| `1`–`8` | Jump to a band |
| `Enter` | Hold the band · `j`/`k` picks type, freq, gain, Q, slope or on, `h`/`l` turns it, `H`/`L` in strides |
| `Esc` | Let go, then leave the panel for the chain |

Frequencies walk the ISO sixth-octave centres, so a band reads `2.5k` and never
`2487`; a stride is an octave of them. Gain moves 0.5 dB a press and 3 dB with
a stride. A control the band type does not use — a bell has no slope, a matched
shelf no Q — is greyed and will not move.

**The compressor, reverb, delay, tape, vintage sampler, time processor, pitch shifter, limiter, vocoder, filter, saturator, gate and utility panels** are
columns of knobs rather than grids, so
`j`/`k` picks one and `h`/`l` turns it straight away; `Enter` still holds, and
holding is what stops `j`/`k` walking off the control being turned. Beside
the knobs, where the pane is wide enough: the compressor's curve with a dot
where the input is hitting it, its gain reduction and the last few seconds
of it; the delay's repeats; a sketch of the reverb's decay.

**The delay** keeps two axes apart that most delays conflate. `mode` is what
the repeats sound like — `digital`, `bbd`, `tape` — and `route` is where they
go — `stereo`, `ping-pong`, `mono`. Any combination: a tape ping-pong is a
real setting here.

| Control | What it does |
|---------|--------------|
| `sync` / `div` / `time` | Follow the tempo on a musical division, or run free in milliseconds. Switching between them **carries the current time over** rather than jumping to a hidden value, and a division too long for the five-second line is halved until it fits and says `clamped` |
| `tmode` | `auto` resolves per mode — a digital delay crossfades, a bucket brigade and a tape repitch, because their clock rate *is* their delay time. `repitch`, `fade` and `jump` override it |
| `fb` | 0–200%. Past 100% the loop sings rather than running away: the in-loop saturator bounds it at `|in| + fb/g` by arithmetic rather than by a clamp. The readout shows the repeat count while there is one, and `sings` when there is not |
| `locut` / `hicut` | Two one-poles **inside the loop**, on at 200 Hz and 6 kHz, so each repeat darkens a little more than the last and the echoes recede rather than repeating a static copy |
| `freeze` | Input off, loop gain exactly one, filters and saturator out of the path — the buffer cycles unchanged rather than darkening away |
| `duck` | One knob, no threshold. The dry input keys an envelope follower that pulls the wet down, to 24 dB at the top of the knob, and never touches the feedback — so the repeat count does not vary with the performance |
| `heads` | Three tape heads at 1 : 2 : 3, seven combinations. Tape mode only; greyed elsewhere |
| `wander` | How far the bucket brigade's clock drifts. BBD only |

In `bbd` the loop's low-pass corner follows the clock — `4096 / 2τ`, a third of
the way up — so a longer delay is a darker one and it compounds: 5 kHz falls
2.4 dB a repeat at 120 ms and 11 dB a repeat at 600 ms. In `tape` the wow is
*multiplied* into the delay time the way a real echo's capstan does, so a long
setting warbles harder than a short one; the flutter and the scrape are added,
because a head's stick-slip does not stretch the tape between two heads.

**Send B ships with the delay** on a new session, synced to a dotted eighth at
100% wet, and the track strip calls that bus `dly`.

**Pan and sends** are cells on the track row, after the record-arm switch:
`h`/`l` reaches them, `Enter` holds one, `h`/`l` moves it. Sends are post-fader
and open from silence. The top bar shows the safety limiter's gain reduction
whenever the mix is loud enough to need it, and nothing when it is not.

### Instrument Panel (`[inst]` tab)

The synths open on their face (see
[Device faces](#device-faces--see-the-sound-eight-knobs-at-a-time-v)); `v`
swaps to the panel: the instrument's own controls boxed in the sections its
front panel draws — OSC, FILTER, ENV — packed into as many columns as the
pane has room for, with the envelope, the filter and the LFO drawn above.
The first control is always the patch selector.

| Key | Action |
|-----|--------|
| `j` / `k` | Move between controls, on through the sections · `k` from a one-knob patch is its bank |
| `h` / `l` | Turn the control under the cursor — a knob by a step, a selector to the next position · on the bank, the next bank |
| `H` / `L` | A stride — a quarter of a knob's travel, or ten places along a selector · on a program, the next bank |
| `[` / `]` | The section before / after |
| `Enter` | Hold the control · `Enter` again types a value |
| `v` | The face |
| `~` | An LFO on the knob under the cursor · `~` again shapes it |
| `a` | Wavetable: move this knob with a source — pick it, `Enter`, `h`/`l` how far, `Enter` keeps |
| `A` | Wavetable: what moves this knob (from a MOD page, everything) |
| `k` | Wavetable, from the top of the panel: onto the source chips, to pick one up and carry it to a knob |
| `e` | Wavetable: on an LFO page, draw its shape · on an oscillator page, edit its table |
| `i` / `w` | Wavetable, on an oscillator page: import a table file (a progress line, `Esc` stops it) / write the table to your library under a name |
| `o` | CS-80, on a channel page: the same control on the other channel |
| `y` / `p` | CS-80, on a channel page: copy the channel / paste it onto this one |
| `Tab` | Next tab (piano roll) |
| `Esc` | Let go, then back to the tracks pane |

On the B3 organ's face, a drawbar page has keys of its own: `h`/`l` the
bar, `j`/`k` pull it out / push it in, `J`/`K` all the way, `0`-`8` dial,
`y`/`p` copy and paste a set, and on every page `t`/`T` the Leslie (fast
and slow / stop). On the panel a drawbar steps a whole position with
`h`/`l`.

The narrow `[synth]` column beside it lists the sections while this tab is
open — `j`/`k` jumps between them, `l` goes into the panel — and the whole
list of controls again when the piano roll is beside it. A patch selector
reloads the whole panel, and every value of it reaches the audio thread.

### Programs and banks

Stepping through programs stays in the bank you are in, the way the
program buttons on a Prophet or a DX7 do, so you can hear one whole bank
by stepping through it.

- On the program (or patch) control, `h`/`l` step the program. Past the
  last one in the bank you come round to its first; before the first, to
  its last. The bank never changes.
- `H`/`L` on the program change the bank and keep the program number —
  program 7 of bank 2 goes to program 7 of bank 3. A shorter bank stops on
  its last program. After the last bank comes the first.
- The Prophet-6 (banks 1–5, then `leads & bass`, `motion pads`, `bass & pluck`, `brass & pads`, `motion & fx`), TEO-5 and DX7 also have their own bank control; `h`/`l`
  on it changes the bank the same way.
- The Jupiter-8 (11–88), Juno-60 (11–78), Juno-106 (A1–B8, then bass, lead and the rest by sound), the Phosphor
  Synth (P, A, B, M, W) and the CS-80 (A, B, then brass, pad 1 and the
  rest by sound) have one patch control
  numbered in banks, so the bank is shown over it: **bank A1 of 28**. On
  the panel it sits on the PATCH box's top line, in the `[synth]` column it
  is the row above the patch, and on the face it is the knob beside it.
  Press `k` from the patch to go up onto the bank, then `h`/`l` change the
  bank (you stay on the same place in it); `j` goes back down to the
  patch. `H`/`L` on the patch do the same without moving. Click the bank to
  put the cursor on it, and scroll or drag over it to turn banks.
- The Odyssey, Little Phatty, Rhodes and B3 have no banks: `h`/`l` come
  round the whole list and `H`/`L` move ten.

The patch control says where in its bank you are — **3/8** is the third of
eight, **12/28** the twelfth registration of the B3's 28 — and when a step
comes round to the start of the bank the bottom line says so: *bank A1
starts over · 1/8 Brass · H/L for bank A2*. Beside a bank knob (Prophet-6,
TEO-5, DX7) it is named by its number, `prog 07`, and on the TEO-5 its
number and kind of sound, `07 lead`, so the whole program name still fits.
Enter and a number jumps to that program of the bank you are in: `57` on a
Prophet-6 is program 57; on the `[inst]` tab's bank row, Enter twice (or a
double-click) and a bank's name (`B5`, `3`, `M`) jumps to that bank. Right-click the
patch or the bank for a menu: next bank, previous bank, next and previous
patch, pick bank. The hint bar says `hl·patch in bank  H/L·bank` while you
are on the patch (`H/L·by 10` where there are no banks). The mouse wheel, a
drag and the Deck's knobs step it just as the keys do. Nothing new is saved
for the bank: songs open on the program they were saved on.

### Piano Roll — Navigation Mode

| Key | Action |
|-----|--------|
| `h` / `l` | Navigate between columns (beats) |
| `j` / `k` | Scroll up/down through notes |
| `1-9` | Jump to column by number (zoomed out so one cell holds more than one grid step: go to that bar) |
| `z` / `Z` | Zoom in / out — from one beat to the whole clip |
| `w` | The whole clip (or the highlight) · `w` again goes back |
| `G` | Go to a bar (the song's bar number, as on the transport) |
| `(` / `)` | The previous / next clip on the track, without leaving the roll |
| `Home` / `End` | The clip's first / last column |
| `PgUp` / `PgDn` | A window back / on |
| `Enter` | Select column (enter edit mode) |
| `n` | Toggle note at cursor (draw or remove) — on an empty track this makes the clip, and the status bar says so |
| `f` | Fold the rows to the song key (rows holding a note stay, out-of-key ones in red) · `f` again unfolds |
| `#` | The roll's snap on / off: off, notes and edges go where placed — a moved note keeps its offset from the grid, a note edge dragged with the mouse lands where you drop it (the snap switch on the roll's settings tab) |
| `,` / `.` | Velocity of the note under the cursor (or the highlight) down / up by 8 · `<` / `>` by 24 |
| `A` | The lane under the notes: velocity first, `[` / `]` for the controllers · `A` again gives the keys back |
| `Esc` | Clear highlights or exit piano roll |

### Piano Roll — The Lane (`A`)

| Key | Action |
|-----|--------|
| `h` / `l` | Walk the columns |
| `k` / `j` | Velocity lane: the column's notes (or the highlight) louder / softer by 4 · a controller: draw its value up / down |
| `K` / `J` | The same, by 16 |
| `[` / `]` | Velocity, mod wheel, bend, aftertouch, any recorded controller, then `poly at` (the cursor row's note) |
| `r` | Velocity: a straight line across the highlight · a controller: a ramp back to the last point |
| `d` | Velocity: back to the default · a controller: clear the point |
| `A` / `Esc` | Give the keys back to the notes / close the lane |
| click / drag | Set the column clicked (top row loudest) / draw a line across the columns |

### Piano Roll — Column/Row Highlighting

| Key | Action |
|-----|--------|
| `Shift+H` / `Shift+Left` | Start/expand column highlight left |
| `Shift+L` / `Shift+Right` | Start/expand column highlight right |
| `Shift+J` / `Shift+Down` | Start/expand row highlight down |
| `Shift+K` / `Shift+Up` | Start/expand row highlight up |
| `d` | Delete notes in highlighted region |
| `y` | Yank (copy) notes in highlighted region |
| `p` | Paste yanked notes at cursor/highlight position |
| `j` / `k` (without shift) | Clear row highlight and move |

### Piano Roll — Column Selected (Right Left Trick)

| Key | Action |
|-----|--------|
| `h` / `l` | Adjust left edge of all notes in column |
| `H` / `L` | Adjust right edge of all notes in column |
| `j` / `k` | Enter row mode (select individual note) |
| `n` | Draw note at cursor position |
| `Esc` | Back to navigation mode |

### Piano Roll — Row Mode (Single Note)

| Key | Action |
|-----|--------|
| `h` / `l` | Adjust left edge of single note |
| `H` / `L` | Adjust right edge of single note |
| `j` / `k` | Move between notes in column |
| `n` | Draw note / toggle note |
| `Esc` | Back to column mode |

### Piano Roll — Edit Mode (Space+E)

Note-level editing. Where the Right Left Trick operates on whole columns, edit mode moves a cursor between individual notes.

**Navigate**

| Key | Action |
|-----|--------|
| `j` / `k` | Move to next note up/down within the same column |
| `h` / `l` | Jump to nearest note in previous/next column |
| `Enter` | Select cursor note for moving |
| `%` | Chance: the note plays less often, 100 → 90 → 75 → 50 → 25 → 10 → 100 |
| `d` | Delete cursor note |
| `u` | Undo |
| `z` / `Z` / `w` | Zoom in / out about the cursor note, the whole clip — as while browsing |
| `Esc` / `e` | Exit edit mode |

**Select** (triggered by `Shift`+direction from navigate)

| Key | Action |
|-----|--------|
| `Shift+J` / `Shift+K` | Extend selection up/down within the column |
| `Shift+H` / `Shift+L` | Extend selection to previous/next column |
| `d` | Delete all selected notes |
| `h` / `j` / `k` / `l` | Begin moving the selection |
| `Esc` | Clear selection, back to navigate |

**Move** (after selecting, or `Enter` on a single note)

| Key | Action |
|-----|--------|
| `h` / `l` | Move selected notes left/right by one grid step |
| `j` / `k` | Transpose selected notes down/up by a semitone |
| `Shift+H` / `Shift+L` | Stretch the right edge (duration) |
| `Shift+J` / `Shift+K` | Stretch the left edge (start position) |
| `%` | Chance: every selected note takes the cursor note's next step down |
| `d` | Delete all selected notes |
| `Esc` | Lock notes in place, clear selection |

### Quantize (Space+Q)

Opens the quantize card over the right of the roll, for the highlighted notes or, with none, the whole clip. `Q` in the roll quantizes straight away with the card's last settings.

| Key | Action |
|-----|--------|
| `j` / `k` | Move between rows (grid, swing, strength, ends, apply) |
| `h` / `l` | Change the row; `H` / `L` by more (strength by 25, swing to the next MPC step) |
| `Enter` | Keep it, from any row |
| `Esc` | Put the notes back as they were |
| `Space` | Play or stop, to hear it |

Strength runs from 0% to 100%. At 100% notes land exactly on the grid; below that they move part of the way, so you can tighten a performance without flattening its feel. Each note remembers where it was played, so quantizing again at another strength works from your playing, and 0% gives the take back. Quantize is a single undoable action — `u` restores the original positions.

### Export panel — Space then small b

Opens the export panel on `▶ export`. See [Export](#export--the-song-as-a-file).

| Key | Action |
|-----|--------|
| `j` / `k` | Move between rows (what, format, mp3, rate, to, export — no mp3 or rate for midi) |
| `h` / `l` | Change the row under the cursor, stopping at the ends |
| `Enter` | On `▶ export`: export · on `to`: choose folder and name · on a setting: step it, round to the first |
| `Esc` | Close · while exporting: cancel, nothing written |
| `Enter` / `Esc` (result card) | Back to the settings / close |

In the `to` list:

| Key | Action |
|-----|--------|
| `↑` / `↓` | Move — the first row is **▶ export here as …** |
| `Enter` | On the first row: use this folder and name · on a folder: walk in, keeping the name · on a file: take its name |
| `←` / `Backspace` on an empty name | Up a folder |
| typing | The name |
| `Esc` | Back to the panel, nothing changed |

### Loop Editor (Space then small l)

| Key | Action |
|-----|--------|
| `h` / `l` | Move loop start left/right |
| `H` / `L` | Move loop end left/right |
| `j` / `k` | Slide the whole brace a grid step |
| `J` / `K` | Leap the brace by its own length |
| `g` | Marker grid: bar, beat, 1/8, 1/16, 1/32 |
| `c` | Brace a clip on this track |
| `a` | Brace the whole song |
| `y` / `x` | Lift / cut what is between the markers, on every track |
| `p` / `P` | Stamp (replace) / layer the lifted section at the brace |
| `2`–`9`… | Type a number first to repeat the next key: `8L`, `4p` |
| `z` | Zoom the lanes to fit the brace |
| `Enter` | Enable/disable loop |
| `Esc` | Exit loop editor |

### Ruler (Space+T)

| Key | Action |
|-----|--------|
| `h` / `l` | Move the cursor a bar (a beat on the tempo and chord rows after `g`) — carries a held change |
| `j` / `k` | Sections row / tempo row / time sig row / chord row — it opens on the tempo row |
| `a` | Type a value here: a tempo (`128`, `92.5`) or a time sig (`7/8`, `3 4`, a lone `3`) — at bar 1 it's the whole song's, later it changes things from that bar on |
| click / double-click / right-click | A row: cursor there / `a` there / that row's menu |
| `d` | Delete the change here (asks) |
| `Enter` | Pick the change here up · `Enter` again puts it down |
| `r` | The tempo here ramps to the next change · again: jumps |
| `g` | Tempo cursor by beats instead of bars |
| `y` / `p` | Copy the change here (or the row inside the loop brace) / paste at the cursor |
| `+` / `-` | The tempo under the playhead |
| `Esc` | Put a held change down · close the ruler |

On the chord row:

| Key | Action |
|-----|--------|
| `a` | Type a chord here: `Cm7`, `F#maj9`, `C/E`, `N.C.` |
| `r` | Learn a chord from the MIDI keyboard · `Enter` takes it · `Esc` cancels |
| `P` | Pick a saved progression from a list: `j`/`k` pick, `h`/`l` key, `Enter` puts it in, a bar a chord · `Esc` cancels |
| `f` | The track you're on follows the chords · again: the next way of following |
| `Enter` | Hold the chord · `h`/`l` move it · `H`/`L` move its end · `Enter` or `Esc` puts it down |
| `d` | Delete the chord here (asks) |
| `y` / `p` | Copy the chord here (or every chord in the loop brace) / paste |
| `g` | Cursor by beats instead of bars |

On the sections row (`k` from the tempo row):

| Key | Action |
|-----|--------|
| `a` | A section starts on this bar — name it |
| `n` | Rename the section the cursor is in |
| `d` | Delete this boundary (asks) — its bars join the section before |
| `Enter` | Loop brace round the section, loop on |
| `J` / `K` | Swap it with the next / previous section — its notes, tempo changes, signatures and chords go with it |
| `y` / `p` | Copy the section with its music / stamp it at the cursor (asks before replacing) |
| `e` | The song ends on this bar · `e` again takes the mark away |

### Transport (Space+1)

| Key | Action |
|-----|--------|
| `h` / `l` | Navigate transport elements |
| `Enter` | Select element (BPM editing, etc.) — on `keep`, the same as `Space+K` |
| `Enter` on `key` | Lock the song key (`-- KEY --`): `h`/`l` tonic, `j`/`k` scale or `off`, `Enter`/`Esc` done — one undo step |
| `Enter` on `cnt` | Count-in: off → 1 → 2 → 4 bars, the same as `Space+C` |
| `Enter` on `punch` | Punch: off → 1 → 2 → 0 bars of pre-roll, the same as `Space` `\|` |
| `+` / `-` | Adjust BPM |

---

## Themes

17 built-in color themes, cycle with `Space+V`:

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

## Where files live

Everything phosphor owns — presets, the theme preference, and sessions you have
not given a path of your own — sits in one directory:

| Platform | Application directory |
|---|---|
| macOS, Linux, BSD | `$HOME/.phosphor` |
| Windows | `%APPDATA%\phosphor`, falling back to `%USERPROFILE%\AppData\Roaming\phosphor` |

Set `PHOSPHOR_HOME` to put it somewhere else — a portable install on a USB
stick, or a scratch directory while you are experimenting. It names the
directory itself, not a parent.

Inside it:

```
<app dir>/config.json                    theme preference
<app dir>/presets/<instrument>.json      one user preset bank per instrument
<app dir>/favourites.json                every instrument's favourites, by name
<app dir>/kits/<name>.json               your own drum kits, each with a <name>.samples/ folder of its sounds
<app dir>/samples/                       the folder `a` lists on a sampler pad
<app dir>/sessions/                      the one projects folder — `Space+S` saves into it, `Space+O` lists it
<app dir>/progressions.json              your chord-progression library
<app dir>/practice.json                  practice-room records (clean BPM per drill)
<app dir>/midi-map.json                  what your MIDI controllers' knobs and pads were taught
<app dir>/autosave/                      saved versions of songs never saved, and the notes that spot a crash
```

A sampler path *typed* into the `/` prompt is looked for as you typed it
first, then in the working directory, then in `<app dir>/samples/`, then in
the app directory itself, with `.wav` tried at each step — so `kick` finds
`samples/kick.wav`. A sound chosen from the list needs none of that: the row
carries the whole path.

Recorded takes are the one thing that does not live here. They are written
beside the session that holds them, in `<session>.samples/` — so `myjam.phos`
keeps its recordings in `myjam.samples/`, and the two move together. The
sampler's `a` list puts that folder at the top of itself, so a take is one
`Enter` away from any other pad.

Both of these folders are lists rather than paths to remember: `Space+O`
shows the sessions, `Space+S` saves into that same list, and `a` on a sampler
pad shows the samples. See
[File Picker](#file-picker--spaceo-spacei-and-a-on-a-sampler-pad) and
[Save Picker](#save-picker--spaces-and-the-first-ctrls).

### If a settings file gets damaged

Phosphor writes each of these files whole or not at all, so a crash, a
power cut or a full disk never leaves half of one. It also keeps a copy
of your last good settings, practice records and progressions beside them
(`config.json.bak` and so on).

If one of them is damaged anyway — say a hand edit went wrong — Phosphor
never writes over it. It renames it to `config.json.unreadable-<date>`
in the same folder, brings back the `.bak` copy, and the bottom bar says
`settings file was damaged · restored from backup`. With no copy to bring
back it says `… reset, old copy kept`: your old file is still there to
fix by hand. A file Phosphor is not allowed to read (its permissions, or
another program holding it) is left exactly as it is — `… could not be
read · left as it is` — and nothing is saved over it until that is fixed.

### How to save and open — the short version

**To save:** press `Space+S` (or `Ctrl+S` on a song you have never saved). A
list of your projects folder opens with a `name` line under it. Type a name —
just the name, like `myjam` — and press `Enter`. Phosphor adds **`.phos`** for
you and writes the file into the folder shown at the top of that box. From
then on `Ctrl+S` saves that same file instantly, no list.

**To open:** press `Space+O`. The same folder opens as a list — your
projects, by name. `j`/`k` to the one you want and `Enter` opens it. Nothing
to type and nothing to remember.

It is **one folder** for both, and it does not move: `<app dir>/sessions/`,
whatever directory you started phosphor from.

### The details

- A session is one file with the **`.phos`** extension — human-readable JSON.
- You never have to type the extension — saving appends `.phos` to whatever
  you enter (a wrong extension is corrected: `mysong.txt` saves as
  `mysong.phos`), and the picker only lists `.phos` files anyway.
- The save picker asks for a **name**, not a path, and shows you the folder
  it will write into at the top of the box — walk somewhere else and that is
  where it goes. `.phos` is added for you, dim after the cursor.
- After the first save, `Ctrl+S` saves straight back to the same file, no
  list and no question. `Space+S` always opens the picker, for saving a copy
  under a new name or into another folder.
- Names have no other rules — anything your filesystem accepts works, except
  a `/` or `\`, which would mean another folder: for those, press `/` and
  type the whole path. Paths are still honoured exactly as typed there, so
  `ideas/jam.phos` saves into an `ideas` folder.
- A project already in the folder is listed dim while you save, so you can
  see what you are about to sit beside — and `Enter` on one takes its name
  for you. Writing over anything asks first. Full keys:
  [Save Picker](#save-picker--spaces-and-the-first-ctrls).
- The open picker lists one folder at a time and walks: `Enter` on a folder
  goes into it, `h` comes back out, typing narrows a long list. For a
  project kept somewhere no list would show it, `/` swaps to a typed path —
  the prompt this replaced, and it still resolves the way it always did.
  Full keys: [File Picker](#file-picker--spaceo-spacei-and-a-on-a-sampler-pad).
- A sampler stores each sound's **path**, never its audio, and both beds —
  the pad map and the zones. A path that has moved keeps its pad rather than
  being dropped: the key goes red and the layer list says `missing`.

The folder a name is saved into and the folder the pickers open on are the
same folder, and it does not depend on where you launched phosphor from:
`<app dir>/sessions/`, made if it is not there yet. It used to prefer a
`sessions/` directory in the working directory when there was one, which
meant the same installation answered one folder from a checkout and another
from anywhere else — a file would be saved correctly and then be missing
from the list, because the save and the list had asked at different moments
from different directories. That rule is gone.

Opening is still forgiving, so nothing saved under it is stranded: a path
typed into the `/` prompt is tried as typed, then against the working
directory, then under the application directory, with `.phos` tried at each
step. `sessions/take3.phos` opens from anywhere, and so does `take3`.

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
    building the whole workspace also wants the GUI stub's windowing headers
    (`libudev-dev libxkbcommon-dev libwayland-dev libgl1-mesa-dev`) — the exact
    list CI uses is in `.github/workflows/ci.yml`
  - **Windows**: WASAPI (included)
- MIDI support requires a connected MIDI device (optional)

### Build

```bash
cargo build --release
```

### Test

```bash
cargo test --workspace  # 2,047+ tests
```

---

## Project Structure

```
phosphor/
├── Cargo.toml                 # Workspace root (phosphor-studio on crates.io)
├── src/main.rs                # CLI entry point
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
│   │       ├── prophet6.rs    # Prophet-6 analog poly with poly mod (500 factory programs)
│   │       ├── p6_programs.bin # The factory programs, from Sequential's SysEx
│   │       ├── teo5.rs        # Oberheim TEO-5, SEM morphing filter + TZFM (256 factory programs)
│   │       ├── teo5_programs.bin # The factory programs, from Oberheim's SysEx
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
│   ├── phosphor-tui/          # Terminal UI frontend
│   │   └── src/
│   │       ├── app/           # Application logic
│   │       │   ├── mod.rs     # App struct, main loop
│   │       │   ├── keys.rs    # Keyboard event handling
│   │       │   ├── piano_roll.rs  # Note editing, yank/paste
│   │       │   ├── clips.rs   # Clip manipulation (move, stretch, duplicate)
│   │       │   ├── tracks.rs  # Track creation, space actions
│   │       │   ├── transport.rs   # Playback, recording, loop sync
│   │       │   ├── sampler_*.rs   # Pad map, keys mode, trim strip, resampling
│   │       │   ├── delete.rs  # Delete with confirmation
│   │       │   ├── undo_redo.rs   # Undo/redo system
│   │       │   └── session_io.rs  # Save/load .phos files
│   │       ├── state/         # Navigation state
│   │       │   ├── mod.rs     # NavState struct, accessors
│   │       │   ├── navigation.rs  # Pane focus, movement, tabs
│   │       │   ├── params.rs  # Synth parameter adjustment
│   │       │   ├── track_ops.rs   # Track management, clip recording
│   │       │   ├── clip_view.rs   # Piano roll state, highlights
│   │       │   ├── menu.rs    # Menus, modals, instrument types
│   │       │   ├── undo.rs    # Undo action definitions
│   │       │   └── ...        # Loop editor, transport UI, etc.
│   │       ├── ui/            # Rendering
│   │       │   ├── mod.rs     # Layout orchestration
│   │       │   ├── top_bar.rs # Transport display
│   │       │   ├── tracks.rs  # Track rows, clip grid
│   │       │   ├── clip_view.rs   # Piano roll, FX panel, instrument panel
│   │       │   ├── overlays.rs    # Menus, modals, confirmations
│   │       │   └── bottom_bar.rs  # Key hints
│   │       ├── session.rs     # Session file format
│   │       ├── splash.rs      # Animated splash screen
│   │       └── theme.rs       # 17 color themes (more in theme/)
│   └── phosphor-gui/          # GUI frontend (planned)
└── architect.md               # Architecture plan and roadmap
```

---

## Configuration

### CLI Options

```
phosphor [OPTIONS]

Options:
    --tui                 Launch TUI frontend (default)
    --gui                 Launch GUI frontend (not yet implemented)
    --buffer-size <N>     Request an audio block size in samples
    --sample-rate <N>     Request a sample rate in Hz
    --no-audio            Disable audio output (time still runs, silently)
    --no-midi             Disable MIDI input
    --no-mouse            Leave the mouse to the terminal for this run
    --export <SESSION> <OUT>
                          Render a session to OUT (.wav or .mp3) and exit
    --range <song|loop>   With --export: the whole song (default) or the loop brace
    --benchmark           Time how fast this computer makes Phosphor's sound, and exit
    --list-devices        Print the inputs and outputs (channels, rate), and exit
    -h, --help            Print help
    -V, --version         Print version
```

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
3. Add the variant to `InstrumentType` in `phosphor-tui/src/state/menu.rs`
4. Wire it into `create_instrument_track()` in `app/tracks.rs`

---

## License

MIT
