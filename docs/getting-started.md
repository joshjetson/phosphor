# Getting started

[Phosphor](../README.md) › Getting started · [All the docs](../README.md#all-the-docs)

This page is for anyone new to Phosphor. It shows what is on the screen, how
to install it, how copy, paste and the mouse work, how to make a first beat,
and how to add a track.

**On this page**

- [Overview](#overview)
- [The main screen](#the-main-screen)
- [Quick Start](#quick-start)
  - [Windows: download and run (no setup)](#windows-download-and-run-no-setup)
  - [Raspberry Pi 4 or 5: download and run](#raspberry-pi-4-or-5-download-and-run)
  - [macOS, Linux, or building it yourself](#macos-linux-or-building-it-yourself)
- [Copy and paste the usual way — Ctrl+C, Ctrl+V](#copy-and-paste-the-usual-way--ctrlc-ctrlv)
- [Using the mouse — click what you'd press](#using-the-mouse--click-what-youd-press)
- [Make a beat with the mouse](#make-a-beat-with-the-mouse)
- [Staying up to date](#staying-up-to-date)
- [Adding a track — Space then small a](#adding-a-track--space-then-small-a)
- [The tour — the first keys, in six cards](#the-tour--the-first-keys-in-six-cards)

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
  [Sends, returns and the master](mixing-and-effects.md#sends-returns-and-the-master)).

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
2. Press small `a` to add an instrument track (a capital `A` turns automation writing on)
3. Select an instrument and press `Enter`
4. Play your MIDI controller — sound comes out. No MIDI keyboard? Press
   `Ctrl+K` and play the letters instead
5. Use `j/k` to navigate synth parameters, `h/l` to adjust values — the
   first one is the patch selector
6. Press `Tab` to reach `[inst]`, the instrument's full panel, laid out in
   columns with room for all of it; `Tab` again for the piano roll
7. Press `Space` then `v` to change the color theme

---

## Copy and paste the usual way — `Ctrl+C`, `Ctrl+V`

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

## Using the mouse — click what you'd press

Phosphor is played from the keys, but you can click too. A click never
does anything new: it does what the key for that thing does, so everything
still undoes the same way.

Keys and mouse always work together, with no setting to switch: click
anything to jump there, then carry on with `h`/`j`/`k`/`l` or the arrows.

- **Click** `menu` at the top left for the Space menu, and `undo` and
  `redo` (`u` and `Ctrl+R`) under it — beside it on a short screen. They
  show from 100 columns; narrower, they are in the menu's undo history.
- **Click** `+ add` over the track names to add a track, as `Space` then small `a`.
- **Click** a pane, a track, a clip or a clip-view tab and the cursor goes
  there — a track is selected the way `Enter` selects it.
- **Click** `m` `s` or the arm dot on a track to mute, solo or arm it.
- **Click** a transport switch (rec, loop, click, count, take) to press it,
  or `PLAY` / `STOP` to start and stop. Click the song strip beside the
  clock to put the playhead on that bar, or the time signature, section
  or chord to open the ruler on that row (`Space` `t`). With the song key
  picked, the wheel steps its tonic.
- **Click a hint** on the bottom bar — `enter·open`, `esc·back` — and its
  key is pressed. A good way to learn the keys.
- **Click** a row of the Space menu or a help topic to run it; click
  outside the menu to close it.
- **Double-click** is `Enter`: a clip opens in the piano roll, the tempo
  holds for `h`/`l`. On a track's level, pan or send it puts it back
  — 0 dB, the centre, off — as in the mixer. On an empty stretch of a track's lane it
  makes a new four-bar clip there (shorter if the next clip comes
  sooner), ready for notes.
- **Click** off the what's-new card to close it, or its `esc`. The tour's
  card takes clicks only on its own keys: `enter`, `h` and `esc`.
- **Wheel** moves through the tracks, the piano roll's notes, or a list.
  `Shift` + wheel moves along the song.
- **Drag** a knob or a fader to turn it — see below.
- **Click** a row of the audio setup (`Space` `G`), the MIDI map, the
  progression editor or an external synth's port list to pick it; a pad
  or zone in the sampler's kit list or a pattern slot on the step grid
  picks it too. The keys written on an audio clip's panel (`[ ]` take,
  `j`/`k` gain) press when clicked, and a chip on a browser's recent strip
  adds that sound again, as its digit.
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

**Numbers.** A number spelled out on a readout line — an EQ band's
`1.2k +3.0 dB Q 0.71`, the reading under a face's knobs — drags like its
knob: up or right for more. Double-click it to type a value.

**Pictures — drag the dots.** A dot or a mark on a picture is a handle:

| Drag | Across | Up |
|---|---|---|
| An EQ band's number on the curve | frequency | gain (a low or high cut: its Q) |
| A synth's filter corner | cutoff | resonance |
| An envelope's corners | attack (its top), decay (its corner), release (its end) | sustain |
| A compressor's knee | threshold | a gentler ratio |
| A gate's threshold line | threshold | — |
| An effect filter's corner | cutoff | resonance |
| A delay's first repeat | its time (the division when synced) | feedback |
| A time unit's `A` or `B` | that line's delay | its depth |
| A pitch shifter's ▼ | the semitones | — |
| A utility's image bar | the width | — |
| A saturator's curve | — | the drive |

The `◀ ▶` beside an effect's sound name, and the ends of a value row on
the Dream Synth, step it back or on, as `h`/`l`.

Where the picture's scale stays put — an EQ's or a filter's frequency, an
EQ's decibels — the handle follows the pointer, so it stays under your
hand at any screen size. Where the picture redraws to fit (an envelope is
drawn to its own length), each cell is one `h`/`l` step. The wheel on a
picked EQ dot turns its Q, and a double-click switches the band on or off.
Drawbars drag on the instrument panel's strip as on the organ's face.
Each drag is one `u`.

**The EQ's chips.** Click a band's chip under the curve to pick it, drag
across for its frequency and up for its gain. Double-click a chip to hold
the band: its type, frequency, gain, Q, slope and on switch come up under
the chips, and each clicks, drags and double-clicks like any other knob.

**Cards.** On the export panel and a note tool's card, click a row to put
the cursor there, click its `◀` or `▶` to step it, and double-click `apply`
or `Export` to run it. The wheel walks the rows.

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
[Cutting clips](editing.md#cutting-clips--the-razor-s-t).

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
  some are highlighted. The wheel on a column nudges it (as `k`/`j`), a
  right-click puts it back (as `d`). Click a column's number over the roll
  to put the cursor there, as typing the number does.
- **Step grid.** Click a step to write or clear it (as `n`); drag along the
  row to paint the rest the same way. Right-click clears (as `x`). Click a
  lane's name to pick it, or a step's number over the grid to put the
  cursor on that step.
- **Audio clips and automation.** Drag a fade's handle sideways for its
  length or up and down for its shape; double-click it for the fades mode.
  An audio clip you hold, or whose gain is not 0 dB, wears a small dB tag
  on its top row: drag it up or down for the gain, double-click it for
  0 dB (`Backspace` in the clip's view). On an automation lane, a drag up
  or down that starts on the line between two points bends it (`,` and
  `.`; `0` straightens it).
- **The ruler.** The wheel over the bar numbers zooms the lanes about the
  bar under the pointer; `Shift` and the wheel scroll along. On the ruler's
  strip (`Space` `t`), press a tempo change, a signature, a chord or a
  section's start and drag it along its row. A section's start moves on its
  own, the music staying put — from the keys, `v` on the sections row holds
  it for `h`/`l`.
- **Sampler and synths.** Drag a zone's end on the rule under the sampler's
  keys; click a sound in a pad's list or a chop setting (drag a chop setting
  to turn it). On the wavetable synth, drag the frame that is playing
  through the table; on the chordulator, drag the ▼ over the split along
  the keys; on the Tonnetz, click a key's chip to play it.
- **Clips.** Press anywhere on a clip and drag to move it: an outline
  follows the pointer, past any other clip, and it lands where you let go,
  covering what is there (see
  [Moving clips](editing.md#moving-clips-over-other-clips)). The first and last cell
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
  [Snap](editing.md#snap--clips-on-the-grid-or-free-)).
- **Right-click** a clip, a lane, a track's name, the bar numbers, a knob
  or a number or a handle on an instrument or an effect, an effect's slot
  or an automation lane for a menu of what you can do there, each item
  with its key (on a Mac,
  `Ctrl`+click too, if your terminal passes it through; see
  [Right-click menu](editing.md#right-click-menu--what-you-can-do-here-)).
  `?` opens the same menu from the keys. In iTerm2, right-clicks reach
  Phosphor only once you tick *Settings › Pointer › General › "Right click
  reported to apps, does not open menu"*.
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

## Make a beat with the mouse

Every step below is a click. Only naming the song needs the keyboard.

1. **Close the card.** On a first run the tour is up: click `enter` on its
   bottom line to read the next card, or `esc` to end it. After an update,
   click anywhere off the what's-new card.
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

---

## Staying up to date

The first time you run a version you have not seen, Phosphor shows a
**what's new** card — a short note on what changed, scrollable with `j`/`k`,
closed with `Esc` or `Enter`. It reads the same summaries kept in
[`CHANGELOG.md`](../CHANGELOG.md).

Phosphor also checks crates.io in the background — at most once every six
hours, and silently if you are offline — and if a newer version is published
it shows a single line in the bottom bar telling you the one command that
updates it: `cargo install phosphor-studio --locked`. Press `Esc` at the track
list to dismiss it. To turn the check off entirely, set
`PHOSPHOR_NO_UPDATE_CHECK=1` in your environment.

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

---

## The tour — the first keys, in six cards

The very first time Phosphor starts on a computer, a small card at the
bottom of the screen walks you through the keys to know first: the Space
menu, adding a track, playing your computer keyboard (`Ctrl+K`), play and
record, the library, and help. The bottom bar says `-- TOUR --`.

- `Enter` (or `l`) shows the next card, `h` the one before. `Enter` on the
  last card finishes.
- `Esc` ends the tour at any card. It does not come back by itself.
- While a card is up, only these keys work, so nothing happens behind it.
  `Ctrl+C` still asks to quit.
- Want it again? `Space` then `h` opens help: the tour is the first topic,
  and `Enter` on it starts the tour. Ending it there takes you back to help.

Someone updating from an earlier version never sees it come up: only a
computer with no Phosphor settings yet gets it by itself.

See also: [Setup](setup.md) · [Instruments](instruments.md) · [Saving and undo](saving-and-undo.md) · [Troubleshooting](troubleshooting.md)
