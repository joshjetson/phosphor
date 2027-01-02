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
  Thirteen built-in synthesizers, a sampler, 19 drum kits, 4,309 patches and 15 effects — <strong>plus your own VST3 and CLAP plugins</strong>.<br/>
  Record audio, tune a voice, arrange a song, export it to WAV, MP3 or MIDI. All from the keyboard, with undo for everything.
</p>

<p align="center">
  <a href="https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-windows-x64.zip"><strong>⬇ Download for Windows</strong></a> &nbsp;·&nbsp; <a href="https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-linux-arm64.tar.gz"><strong>⬇ Download for Raspberry Pi</strong></a> &nbsp;·&nbsp; <a href="docs/getting-started.md#quick-start">install guide</a><br/>
  <sub>Ready to run, nothing else to install · always the newest version · macOS and Linux: the one line below</sub>
</p>

```bash
cargo install phosphor-studio --locked && phosphor
```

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
  factory voices (1,024 in all), a **Prophet-6** with 1,000 programs across
  10 banks, an **Oberheim TEO-5** with all 256, a **Jupiter-8**, a
  **Juno-60** with Roland's own patches, a **Juno-106** with all 128 of its
  factory patches (640 in all), a **CS-80** with two synths on every key, a
  **B3** organ, an **ARP Odyssey** with all three filter revisions, a
  **Little Phatty**, a physically modelled **Rhodes**, the **Phosphor
  Synth** with wavetables and wave sequencing, and a modern **Wavetable**
  synth whose tables you can draw, import and edit. 4,309 patches, built in.
- 🎛️ **A step sequencer that thinks in chords.** Any step can be a whole
  chord — major, minor, sevenths, quartal, or *diatonic* so it follows the
  scale — with its own voicing, and Euclidean rhythms spread hits with one
  knob. Put the chord device on a **sampler** and one key plays your sample
  as a full chord. We haven't seen another DAW do either.
- 🎤 **Effects you can see.** Fifteen built-in effects, from an 8-band EQ to
  **Tune**, an auto-tune that follows your song's key and chords — or the
  notes you play — from natural to robot. Play the song with an effect open
  and its meters and the live spectrum show what it does. Keep any setting
  as a preset for every song.
- ✂️ **Quick ideas, fast.** Type a rhythm — `bd*2 [~ sn] hh*8` — and it
  plays as a clip. Record what your browser plays and `C` chops it across a
  sampler's keys. Loop a sixteenth on the bar numbers and stamp it into a
  fill; `g` joins clips. Follow a drum machine's MIDI clock, and check a
  song's loudness or write its stems from the command line.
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

## Install

- **Windows:** [download the zip](https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-windows-x64.zip),
  extract it, right-click inside the folder, choose **Open in Terminal**
  and type `.\phosphor.exe`.
- **Raspberry Pi 4 or 5:** [download it](https://github.com/joshjetson/phosphor/releases/latest/download/phosphor-linux-arm64.tar.gz)
  and follow the [four commands](docs/getting-started.md#raspberry-pi-4-or-5-download-and-run).
- **macOS and Linux:** `cargo install phosphor-studio --locked`, then run
  `phosphor`. It needs Rust from [rustup.rs](https://rustup.rs) (and on
  Linux the ALSA headers) — see [the install guide](docs/getting-started.md#macos-linux-or-building-it-yourself).

The first time it starts, a short tour shows you the main keys. `Esc` skips
it; `Space` then `h` brings it back.

### Prefer a window? (optional)

Phosphor lives in the terminal. If you'd rather have a window of its own,
`phosphor --gui` opens the same Phosphor — every screen, every key — with a
soft neon glow, smooth pictures and the mouse working everywhere.

<p align="center">
  <img src="assets/window.jpg" alt="The window version: the piano roll glowing while the song plays" width="720"/>
</p>

- **Get it.** The Windows download already has it: type
  `.\phosphor.exe --gui`. On a Mac or Linux, install with
  `cargo install phosphor-studio --locked --features gui`, then run
  `phosphor --gui`. (Raspberry Pi builds leave it out.)
- **In the Dock or the menus.** On a Mac, `sh assets/macos/make-app.sh`
  from a copy of the source makes a Phosphor app for your Applications
  folder. On Linux, `assets/linux/phosphor.desktop` adds it to the menus.
- **Try first.** `Cmd+G` steps the glow between full, soft and off;
  `Cmd+=` and `Cmd+-` change the text size (`Ctrl+Shift` with `G`, `=` and
  `-` on Windows and Linux); `Space` then `*` sets the motion. Drag an EQ's
  dot, a filter's corner or a fader, right-click anything, and drop a WAV
  on the window to bring it in.

More in [Window version](docs/setup.md#window-version-optional).

---

## Make your first beat (five minutes)

1. **Drums.** Press `Space` then small `a` to open the add browser. Press
   `h` to reach the families on the left, `j` down to **Tracks**, `l` into
   its list, `j` to **Step sequencer**, and `Enter`. You land on its grid,
   playing the 808 kit.
2. **Write the beat.** `n` writes a hit, `h`/`l` move along the steps and
   `j`/`k` move between the sounds (`BD` kick, `SD` snare, `CH` hats).
   Press `Space` twice to play, and twice again to stop.
3. **A synth.** `Space` then small `a` again, `h` and `k` up to **Synths**,
   `l` into the list, choose one and press `Enter` (the card on the right
   shows its patches). The new track is armed, so it
   plays straight away from your MIDI keyboard — or press `Ctrl+K` and play
   your letters: `a s d f…` are the white keys, `w e t y…` the black ones.
4. **Record or draw the notes.** To record, press `Space` then `r` (record
   on), `Space` twice to roll, play, and `Space` twice to stop. Played
   something good without recording? `Space` then capital `K` keeps it. To
   draw instead, press `Space` then `3`, and `Tab` until `[piano]` is lit:
   `h`/`l` move in time, `j`/`k` in pitch, and `n` draws a note (the first
   one makes the clip).
5. **Loop it.** `Space` then small `l` opens the loop brace: `c` braces the
   track's clip, `Enter` turns the loop on, `Esc` leaves. Or drag along the
   bar numbers over the lanes — as little as a sixteenth when zoomed in.
6. **Keep it.** `Ctrl+S` saves the song. `Space` then small `b` opens the
   export panel: `Enter` on `▶ export` writes a WAV (or MP3, or MIDI).

Made a mistake? `u` undoes anything, `Ctrl+R` redoes. Prefer the mouse?
There is a [twelve-click version](docs/getting-started.md#make-a-beat-with-the-mouse).

---

## Find your way around

- **`Space` opens everything.** Every action, each on a letter, in five
  groups. `Space` then `/` searches every action and every key: type a word,
  `Enter` runs it.
- **`Space` then `h` is help:** a card for every part of Phosphor. The tour
  is the first topic.
- **`Space` then capital `L` is the library:** one search over every sound —
  every patch, kit, preset and effect sound. `*` stars a sound, and `Space`
  then capital `F` lists your stars.
- **The bottom line** always shows the keys that work where you are, and a
  tag like `-- KEYS --` names any mode you are in.
- **Every key**, A to Z, is in [Shortcuts, A to Z](docs/keys-a-to-z.md).

---

## What's new

- **0.3.202 — Tune plays your notes.** Tune can follow the notes you play
  instead of the key — from a controller, the computer keyboard or a lead
  synth's track — and the voice snaps to the nearest held note. `r` learns
  the scale from what you play.
  [More…](docs/mixing-and-effects.md#tune--auto-tune-that-follows-your-song)
- **0.3.201 — Tune, and drag anything that looks draggable.** An auto-tune
  that follows your song's key and chords, from natural to robot; and EQ
  dots, filter corners, envelope points, fades and more now drag.
  [More…](docs/mixing-and-effects.md#tune--auto-tune-that-follows-your-song)
- **0.3.200 — Join clips, and loop a sixteenth.** `g` joins selected clips;
  drag the loop on the bar numbers down to a sixteenth and copy it across
  every track to build a fill.
  [More…](docs/arranging.md#loop-a-small-part-copy-it-make-a-fill)
- **0.3.199 — See the sound go through an effect.** Play the song with an
  effect open: in and out meters on every effect, and the spectrum behind
  the EQ's curve, so a boost or a cut is something you can see. `i` steps
  it. The EQ's high-pass and low-pass now switch on when you turn them.
  [More…](docs/mixing-and-effects.md#see-the-sound-go-through-an-effect-i)

Every release is in the [CHANGELOG](CHANGELOG.md); older highlights are in
[Earlier highlights](docs/whats-new.md).

---

## All the docs

Each page is one topic, in plain words, with a list of its sections at the top.

| Page | What's in it |
|------|--------------|
| [Getting started](docs/getting-started.md) | Installing, the window version, the main screen, copy and paste, a beat with the mouse, adding a track, the tour, staying up to date |
| [Using the mouse](docs/getting-started.md#using-the-mouse--click-what-youd-press) | What a click, a double-click, a drag, the wheel and a right-click do on every screen |
| [Setup](docs/setup.md) | MIDI gear, playing your computer keyboard, poly aftertouch, MIDI learn, themes, settings and command-line options |
| [Window version](docs/setup.md#window-version-optional) | Optional: the same Phosphor in a window of its own (`phosphor --gui`) — the glow, text size, motion, the icon and a Mac app |
| [Instruments](docs/instruments.md) | Every synth and its patches, patch highlights, CLAP and VST3 plugins |
| [The drum rack and the sampler](docs/sampler-and-drums.md) | The drum kits, the sampler, keys mode, chop, your own kits |
| [Sounds](docs/sounds.md) | Presets, favourites and the library |
| [Editing](docs/editing.md) | Clips (loop, linked, moving, snap, the razor, joining clips, the right-click menu), the piano roll, velocity, chance, note tools, Euclidean rhythms |
| [Pattern lanes](docs/pattern-lanes.md) | Type a rhythm in Strudel's mini-notation — `bd*2 [~ sn] hh*4` — and it plays as a clip; change it while the song plays |
| [Recording](docs/recording.md) | Count-in, keep what you played, audio tracks and inputs, fades, comping and punching in |
| [Sample from your browser](docs/recording.md#sample-from-your-browser--record-what-the-computer-plays) | Record what the computer plays — a video, a song — onto a track, then chop it |
| [Auto chop](docs/sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads) | Cut a clip — a recording, or chords you played — onto a sampler's keys or pads, with a clip that plays it back |
| [Automation and movement](docs/automation.md) | LFOs on any knob, automation lanes, device faces, motion and the scope |
| [Arranging a song](docs/arranging.md) | Tempo changes and time signatures, time-stretch, looping a sixteenth and stamping it into a fill, sections, groups, freeze and bounce |
| [Chords and scales](docs/chords-and-scales.md) | The chord track, Chordulator, Tonnetz, the song key |
| [Mixing and effects](docs/mixing-and-effects.md) | Sends, returns and the master, the mixer, sidechain, every effect, effect presets, and the live meters and spectrum (`i`) |
| [Tune](docs/mixing-and-effects.md#tune--auto-tune-that-follows-your-song) | Auto-tune that follows your chord track and key, or the notes you play: natural or robot, a note strip, the voice's pitch drawn live |
| [Pitch editing](docs/mixing-and-effects.md#pitch-editing--fix-a-recorded-vocal-note-by-note) | Fix a recorded vocal note by note: move notes, snap them to your chords by an amount, flatten a vibrato — the take itself never changed |
| [Import and export](docs/import-export.md) | Exporting songs and stems, importing WAV and MP3, MIDI files |
| [Command-line tools](docs/command-line.md) | Without opening Phosphor: stems, loudness against Spotify and Apple targets, what changed between two saves, kept versions, a song's summary |
| [Playing live](docs/live-performance.md) | Hardware synths (MIDI out), MIDI clock out, following another box's clock, the Dream Synth, Wingman, the playground, the Phosphor Deck |
| [Fingers, the practice room](docs/practice.md) | The jazz-piano technique trainer |
| [Saving, undo and your files](docs/saving-and-undo.md) | Saved versions, undo history, where files live, damaged settings |
| [Shortcuts, A to Z](docs/keys-a-to-z.md) | Every key, by what you want to do |
| [Controls, screen by screen](docs/controls.md) | Every key on every screen, in tables |
| [Troubleshooting](docs/troubleshooting.md) | No sound, right-click in iTerm2, will my computer keep up, common questions |
| [Features in detail](docs/features.md) | The whole feature list in one place: engine, instruments, effects, editing, recording, files |
| [Building and contributing](docs/development.md) | Architecture, building from source, the project's files, contributing, license |
| [Earlier highlights](docs/whats-new.md) | Highlights from earlier releases |

---

## License

MIT — see [LICENSE](LICENSE). Want to help build it? See
[Building and contributing](docs/development.md#contributing).
