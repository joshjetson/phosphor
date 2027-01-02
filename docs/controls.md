# Controls, screen by screen

[Phosphor](../README.md) › Controls, screen by screen · [All the docs](../README.md#all-the-docs)

Every key on every screen, grouped by where you are: the Space menu, the pickers, the tracks pane, the piano roll and the rest. Use it as a reference when you want to know what a key does in one place.

**On this page**

- [Controls](#controls)
  - [Global](#global)
  - [Space Menu](#space-menu)
  - [Preset Browser (Space then small w, or w on an instrument's panel)](#preset-browser-space-then-small-w-or-w-on-an-instruments-panel)
  - [File Picker — Space+o, Space+i, and a on a sampler pad](#file-picker--spaceo-spacei-and-a-on-a-sampler-pad)
  - [Save Picker — Space+s, and the first Ctrl+S](#save-picker--spaces-and-the-first-ctrls)
  - [Step Sequencer (a track type — drives any instrument)](#step-sequencer-a-track-type--drives-any-instrument)
  - [Tracks Pane](#tracks-pane)
  - [Automation Lane (A on the tracks pane, then Enter on a lane)](#automation-lane-a-on-the-tracks-pane-then-enter-on-a-lane)
  - [Volume Fader (navigate to vol with h/l, then Enter to lock)](#volume-fader-navigate-to-vol-with-hl-then-enter-to-lock)
  - [Clip Operations (navigate to a clip with h/l, then Enter to lock)](#clip-operations-navigate-to-a-clip-with-hl-then-enter-to-lock)
  - [Effects ([trk fx] tab and the panel behind a slot)](#effects-trk-fx-tab-and-the-panel-behind-a-slot)
  - [Instrument Panel ([inst] tab)](#instrument-panel-inst-tab)
  - [Programs and banks](#programs-and-banks)
  - [Piano Roll — Navigation Mode](#piano-roll--navigation-mode)
  - [Piano Roll — The Lane (A)](#piano-roll--the-lane-a)
  - [Piano Roll — Column/Row Highlighting](#piano-roll--columnrow-highlighting)
  - [Piano Roll — Column Selected (Right Left Trick)](#piano-roll--column-selected-right-left-trick)
  - [Piano Roll — Row Mode (Single Note)](#piano-roll--row-mode-single-note)
  - [Piano Roll — Edit Mode (Space+e)](#piano-roll--edit-mode-spacee)
  - [Quantize (Space+q)](#quantize-spaceq)
  - [Pitch editing — -- PITCH -- (Enter on an audio clip's panel)](#pitch-editing----pitch----enter-on-an-audio-clips-panel)
  - [Export panel — Space then small b](#export-panel--space-then-small-b)
  - [Loop Editor (Space then small l)](#loop-editor-space-then-small-l)
  - [Ruler (Space+t)](#ruler-spacet)
  - [Transport (Space+1)](#transport-space1)
  - [Audio and MIDI setup (Space+g)](#audio-and-midi-setup-spaceg)
  - [Window version (phosphor --gui)](#window-version-phosphor---gui)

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
| `?` | The right-click menu for what the cursor is on, from the keys (a right-click, or `Ctrl`+click on a Mac, opens the same one) |

The mouse works on every screen alongside these keys — see
[Using the mouse](getting-started.md#using-the-mouse--click-what-youd-press).
The window version adds a few keys of its own — see
[Window version](#window-version-phosphor---gui) below.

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
| `Space` then small `r` | Toggle recording |
| `Space` then capital `R` | Automation: every lane you overrode by turning its knob plays again (capital R); see [Automation lanes](automation.md#automation-lanes--knobs-moving-over-the-song-a) |
| `Space` then capital `A` | Write automation on or off: knob moves record into their lanes while the song plays (the transport's `write` cell; a small `a` adds a track); see [Recording knob moves](automation.md#recording-knob-moves-space-then-capital-a) |
| `Space` then capital `W` | Automation write mode: touch or latch (a small `w` is presets) |
| `Space` then capital `K` | Keep what you just played — a clip of it on the track you played (a small `k` moves the menu's cursor); see [Keep what you just played](recording.md#keep-what-you-just-played-spacek) |
| `Space` then small `l` | Edit loop region (a capital `L` is the library) |
| `Space` then small `m` | Toggle metronome (a capital `M` is the mouse) |
| `Space` then capital `C` | Count-in — off, 1, 2 or 4 bars of click before recording; see [Count-in](recording.md#count-in--a-bar-of-click-before-you-record-spacec) |
| `Space` `\|` | Punch — record only inside the loop brace, with 1, 2 or no bars of pre-roll before it; see [Comping and punching in](recording.md#comping-and-punching-in--the-best-of-every-take-e-space-) |
| `Space` `!` | Panic — kill all sound |
| `Space` then small `a` | Add a track — the add browser: families (recent, favourites, synths, drum kits, samplers, plugins, audio track · sequencer · external synth · group), `l` for an instrument's patches, `/` searches every patch name, `Enter` adds after the track you are on; see [Adding a track](getting-started.md#adding-a-track--space-then-small-a) |
| `Space` `s` | Save project — the save picker: the folder listed, a name line to type into |
| `Space` `o` | Open project — a list of that same folder; `/` types a path instead. A `.mid` there opens as a new song. Asks first if the open song has unsaved changes |
| `Space` `i` | Import — a `.wav` or `.mp3` as a clip on an audio track, or a `.mid` file's tracks into the song; see [Import a WAV or MP3](import-export.md#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i) and [MIDI files](import-export.md#midi-files--bring-a-song-in-send-one-out) |
| `Space` `d` | Delete selected track/clip (with confirmation) |
| `Space` `e` | Enter edit mode (note-level piano roll editing) |
| `Space` `;` | The groove card for the clip in the piano roll: swing and push, played without moving the notes |
| `Space` `"` | A pattern — the clip at hand's, or a new pattern clip — typed in Strudel's mini-notation (`bd*2 [~ sn] hh*4`); see [Pattern lanes](pattern-lanes.md) |
| `Space` `q` | The quantize card for the highlight or the clip — see [Note tools](editing.md#note-tools--quantize-swing-groove-legato-strum-q--) |
| `Space` then small `w` | Instrument presets — save / load / find / rename / delete, for every song on this computer (`w` on the panel too); see [Presets and favourites](sounds.md#presets-and-favourites--your-sounds-in-every-song-w--spacef) |
| `Space` then capital `F` | Favourites — every starred sound of every instrument; `Enter` loads one, `a` adds a track with it (a small `f` is the practice room) |
| `Space` then capital `L` | The library — search every sound as you type: patches, presets, kits, effect sounds, plugins; `Enter` loads, `Ctrl+T` adds a track, `*` stars, `Tab` narrows (a small `l` is the loop); see [The library](sounds.md#the-library--search-every-sound-space-then-capital-l) |
| `Space`, then `Enter` on **bounce** | Bounce the track you're on to audio on a new track, the original muted — the same as `b` on its row. It has no letter after `Space`, so a slip on the way to export can't bounce; see [Bounce](arranging.md#bounce--a-track-to-audio) |
| `Space`, then `Enter` on **auto chop** | Cut the clip at hand onto a new sampler's keys, with a clip that replays it — the same as `C` on the clip; see [Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads) |
| `Space` `v` | Cycle color theme |
| `Space` then capital `M` | Mouse on or off, remembered; see [Using the mouse](getting-started.md#using-the-mouse--click-what-youd-press) |
| `Space` `*` | Motion — off, calm or full: sparks, glow and the SOUNDING readout while the song plays, remembered; see [Motion](automation.md#motion--the-screen-moves-with-the-music-space) |
| `Space` `=` | The scope — the mix as a vectorscope and a spectrum, in the clip view's place; `Esc` or `Space` `=` again closes it; see [Motion](automation.md#motion--the-screen-moves-with-the-music-space) |
| `Space` then small `f` | Fingers — the practice room (a capital `F` is favourites); see [Fingers](practice.md#fingers--the-practice-room) |
| `Space` `x` | The playground — circles to launch, two decks to mix; `Space` `x` again goes back; see [The playground](live-performance.md#the-playground--launch-loops-mix-two-decks-spacex) |
| `Ctrl+K` | Keys — play the computer keyboard (a row of the menu, and works with it open); see [Play your computer keyboard](setup.md#play-your-computer-keyboard--ctrlk) |
| `Space` then small `c` | MIDI map — what your controller's knobs and pads do; see [MIDI learn](setup.md#teaching-it-your-knobs-and-pads--midi-learn-m) |
| `Space` then small `b` | Export — the song as a WAV, MP3 or MIDI file; see [Export](import-export.md#export--the-song-as-a-file) |
| `Space` `g` | Audio & MIDI setup — input, output (`Enter` on either, or `i` / `O`, chooses the device), latency and its nudge, test tone; `Tab` for the MIDI tab, where the MIDI clock goes, and `f` there to follow an input's clock; see [Choose your input and output](recording.md#choose-your-input-and-output-a-mic-on-your-interface), [Audio tracks](recording.md#audio-tracks--record-a-voice-a-guitar-a-mic), [MIDI clock](live-performance.md#midi-clock--drum-machines-in-time) and [Following a clock](live-performance.md#following-a-clock--play-in-time-with-your-gear) |
| `Space` `t` | The ruler — song sections, tempo changes, time signatures and chords; see [the ruler](arranging.md#tempo-changes-and-time-signatures--the-ruler) and [Arranging](arranging.md#arranging--sections-groups-freeze) |
| `Space` `#` | Snap on or off for clips on the lanes, as `#` on the tracks pane; see [Snap](editing.md#snap--clips-on-the-grid-or-free-) |
| `Space` `` ` `` | Grid — the list of grids clips snap to on the lanes: auto, bar, 1/2, beat, 1/8, 1/16, 1/32, 1/4T, 1/8T, 1/16T; see [Snap](editing.md#snap--clips-on-the-grid-or-free-) |
| `Space` `?` | Actions — the right-click menu for the clip or track the cursor is on; see [Right-click menu](editing.md#right-click-menu--what-you-can-do-here-) |
| `Space` `u` | Saved versions — the song as it was, kept on its own; `Enter` goes back to one; see [Saved versions](saving-and-undo.md#saved-versions--spaceu) |
| `Space` `z` | Undo history — every step, newest first; `Enter` moves the song to one; see [Undo history](saving-and-undo.md#undo-history--spacez) |
| `Space` `h` | Open help — a topic for every part of the program, `Enter` opens one as a reference card, `j`/`k` scrolls it. The first topic, **tour**, starts the tour; see [The tour](getting-started.md#the-tour--the-first-keys-in-six-cards) |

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

On a built-in effect (`w` on its panel, its face, or its row in the rack) the
same window lists your presets of that effect, then its factory presets
marked `factory`: `Enter` loads one onto the effect, `n` and `d` work on
yours only, and `W` on the effect saves without the window. See
[Effect presets](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w).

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

### File Picker — Space+o, Space+i, and `a` on a sampler pad

| Key | Action |
|-----|--------|
| `j` / `k` | Move the cursor — arrows, `Ctrl+N`/`Ctrl+P` and `PgUp`/`PgDn` too |
| `Enter` | A folder: walk into it. A file: open the project (a `.mid` opens as a new song), import the file (Space+i: an audio file as a clip, a MIDI file's tracks), or land the sound |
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

### Save Picker — Space+s, and the first Ctrl+S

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
after Space+i walked to a folder of sounds.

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

1. `Space` then small `a` → the **Tracks** family → **Step sequencer** → `Enter`. You land on the grid.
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
  [Chance](editing.md#chance--notes-that-sometimes-play).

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
| `%` | grid / step panel | Chance: the step plays less often, 100 → 90 → 75 → 50 → 25 → 10 → 100 (see [Chance](editing.md#chance--notes-that-sometimes-play)) |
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
| `#` | Snap on / off for clips — see [Snap](editing.md#snap--clips-on-the-grid-or-free-) |
| `` ` `` | The next grid clips snap to: auto, bar, 1/2, beat, 1/8, 1/16, 1/32 and the triplets 1/4T, 1/8T, 1/16T |
| `?` | The right-click menu for what the cursor is on — see [Right-click menu](editing.md#right-click-menu--what-you-can-do-here-) |
| `p` on the label | Paste the yanked clip(s) at the playhead |
| `Shift+J` / `Shift+K` | Select a run of tracks |
| `g` on a row | Group the selected tracks (or the one under the cursor) |
| `g` on clips | Join the selected clips into one (on a single held clip, it and the next) — see [Joining clips](editing.md#joining-clips--several-clips-made-one-g) |
| `b` / `B` | Bounce the track (or the clips picked) to audio on a new track / replace the track with its audio (asks) |
| `G` | Ungroup — the tracks stay |
| `f` | Fold / unfold a group's tracks |
| `F` | Freeze the track / unfreeze it |
| `z` / `Z` | Zoom the lanes in / out (1 to 128 bars across) — on an automation lane too |
| `[` / `]` | Scroll the lanes back / forward by half a screen; on an automation lane, the lane's control before / after |
| `A` | Show or hide the track's automation lanes; see [Automation lanes](automation.md#automation-lanes--knobs-moving-over-the-song-a) |
| `S` on a clip | Split it at the playhead (to the nearest sixteenth) |
| `t` | Razor mode: `h`/`l` move the cut line, `H`/`L` a bar, `j`/`k` a track, `Enter` or a click cuts, `Esc` ends it (also the `✂` left of the bar numbers) |
| `Enter` on `in1` | Audio tracks: the input it records — in1 → in2 → 1+2 → `sys` (the computer's own sound) |
| `o` on `sys` | Mac: what `sys` records — one app, or all computer audio |
| `C` on a clip | Auto chop: what it plays — a clip of notes through its instrument first — onto a new sampler track under it, with a clip that replays it |
| `"` | A pattern: on a clip, its pattern to change; anywhere else on an instrument or drum track, a new pattern clip at the playhead (`-- PATTERN --`); see [Pattern lanes](pattern-lanes.md) |
| `Enter` on `fol` | Instrument tracks: follow the chord track — off → scale → chords → voicing |
| `i` | Audio tracks: monitoring on / off |
| `I` | Import a `.wav`, `.mp3` or `.mid` — the Space+i list; an audio file lands at the playhead on this audio track, or a new one below |
| `~` on `vol`, pan or a send | An LFO on it · `~` again shapes it; the cell reads where it is now |

The lanes are a window on the song. They follow what you are doing — the
clip under the cursor, the loop brace, the playhead while playing — so
nothing past bar sixteen is ever out of reach. Each clip shows a small
picture of its notes: low notes low, high notes high, so a bass line, a
chord part and a drum pattern look different before you open them.

### Automation Lane (`A` on the tracks pane, then `Enter` on a lane)

| Key | Action |
|-----|--------|
| `h` / `l` | Walk the lane a grid step |
| `H` / `L` | Jump to the point before / after |
| `k` / `j` | Draw the value up / down · `K` / `J` by more |
| `a` | Add a point here |
| `Enter` | Hold the point under the cursor, to move it · `Esc` lets it go |
| `,` / `.` | Bend the segment from here |
| `0` | Straighten it again |
| `\|` | The segment holds its value to the next point (a step) · again: it slopes |
| `d` / `D` | Delete the point / clear the whole lane (asks) |
| `y` / `p` | Copy the point (or every point in the loop brace) / paste |
| `[` / `]` | The track's lane before / after |
| `c` | Pick the control the lane draws |
| `Backspace` | A lane you overrode by turning its knob plays again |
| `Esc` | Hand the keys back to the tracks |

With the mouse: a click on the lane adds a point, a drag moves a point, a
drag from empty lane draws a straight ramp, a drag up or down on the line
between two points bends it, and a right-click deletes a point. See
[Automation lanes](automation.md#automation-lanes--knobs-moving-over-the-song-a).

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
| `c` | Print this linked copy as a clip of its own (it keeps its notes); on a pattern clip of its own, print the pattern to notes |
| `"` | The clip's pattern, to change — or, on a clip of notes, a pattern to replace them (asks) |
| `o` | Clip loop on/off — then `L` repeats the start across the clip |
| `S` | Split it at the playhead — the right half stays held |
| `t` | Razor mode (see Tracks Pane) |
| `g` | Join it with the next clip on the track — `g g g` keeps going; recordings are rendered into one, with a progress line and `Esc` to cancel |
| `[` / `]` | Audio clips: the take before / after |
| `j` / `k` | Audio clips: clip gain down / up by 1 dB (`Backspace` in its clip view puts it back to 0 dB; on the lanes, drag the gain tag, double-click it for 0 dB) |
| `C` | Auto chop: the clip's sound — a clip of notes through its instrument first — onto a new sampler track under it, with a clip that replays it |
| `w` / `W` | Audio clips: sync — follow the tempo by beats, smooth, repitch, or off |
| `<` / `>` | Audio clips: the tempo it was made at, down / up by 1 |
| `{` / `}` | Audio clips: that tempo halved / doubled |
| `0`–`9` | Audio clips: type that tempo |
| `f` | Audio clips: the fades mode — `h`/`l` fade in, `H`/`L` fade out, `j`/`k` shape, `x` crossfade, `Backspace` clear, `Esc` done |
| `F` | Audio clips: a fade to the playhead from the nearer end |
| `Esc` | Unlock clip (back to element navigation) |

Clips never overlap: the clip you move wins. See
[Moving clips over other clips](editing.md#moving-clips-over-other-clips). Note
positions keep their place in time when a clip is stretched or trimmed, and
every change reaches the audio thread at once.

### Effects (`[trk fx]` tab and the panel behind a slot)

Six insert slots on every track, every bus and the master. The `[trk fx]` tab
is the chain; `Enter` on a slot opens that effect's panel in the wide pane
beside it. Adding an effect drops it at its canonical place in the chain
(`gate → tune → vocoder → EQ → comp → saturator → vintage sampler → tape → filter → time processor → pitch shifter → delay → reverb → plugins → utility → limiter`) and never moves what
is already there.

| Key | Where | Action |
|-----|-------|--------|
| `j` / `k` | chain | Move between slots |
| `a` | chain | Add an effect · `d` removes one (it asks) |
| `Enter` | chain | Open the slot's panel |
| `b` | chain, panel | Bypass — the slot stays, the effect steps aside |
| `[` / `]` | chain | Move the slot earlier / later |
| `~` | panel | An LFO on the control under the cursor · `~` again shapes it |
| `i` | panel, face | The sound going through the effect: in and out, out alone, or off — meters on every built-in effect, the spectrum behind the EQ's and the filter's curve |
| `w` | panel, face, chain | The effect's presets — yours, then its factory ones; `Enter` loads one (see [Effect presets](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w)) |
| `W` / `*` | panel, face, chain | Save a preset without the window / star the sound |
| `o` | EQ panel, face | The band under the cursor on or off |
| `f` | vocoder panel | Hold: the voice frozen where it is · `f` again lets go |
| `Enter` / `m` / `d` | an LFO's row, under the slots | Open its panel / mute it / remove it (it asks) |

**The effects browser** (`Enter` on a track's `fx` cell, or `a` in the
chain):

| Key | Action |
|-----|--------|
| `h` / `l` | The sections (Recent, Favourites, EQ & filter, Dynamics, Drive & colour, Space & time, Pitch & voice, MIDI effects, Audio processing, Plugins) / the list |
| `j` / `k` | Move down / up the list |
| `Enter` | Add the effect — or, on a preset under it, the effect with that preset |
| `w` | The effect's presets, under it · `w` again folds them |
| `*` | Star the effect (favourites) |
| `/` | Search by name as you type · `Backspace` widens |
| `1`–`4` | Add a recent pick |
| `Esc` / `q` | Close |

An effect that can't go on this track is greyed, with the reason beside it.

**The EQ, compressor, reverb and delay open on their face** — a big picture
and eight knobs, `j`/`k` to pick, `h`/`l` to turn; `v` swaps to the panels
below (see [Device faces](automation.md#device-faces--see-the-sound-eight-knobs-at-a-time-v)).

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
| `o` | The band on or off, held or not (on the face too) |
| `Enter` | Hold the band · `j`/`k` picks type, freq, gain, Q, slope or on, `h`/`l` turns it, `H`/`L` in strides |
| `Esc` | Let go, then leave the panel for the chain |

Frequencies walk the ISO sixth-octave centres, so a band reads `2.5k` and never
`2487`; a stride is an octave of them. Gain moves 0.5 dB a press and 3 dB with
a stride. A control the band type does not use — a bell has no slope, a matched
shelf no Q, a high-pass no gain — is greyed, will not move, and says what
shapes the band instead.

**Bands 1 and 8 start off.** Band 1 is a high-pass at 30 Hz and band 8 a
low-pass at 18 kHz, switched off so that putting an EQ in changes nothing.
An off band is drawn on the curve as a hollow ring, its numbers dim, and it
picks like any other. Turn an off band's frequency, gain, Q, slope or type
and it switches on — one `u` takes back both the turn and the switch — or
switch it with `o`. With the mouse, drag a band's dot (across for
frequency, up for gain, the wheel for Q once picked) and double-click it to
switch it on or off.

**The compressor, reverb, delay, tape, vintage sampler, time processor, pitch shifter, limiter, vocoder, filter, saturator, gate, utility and Tune panels** are
columns of knobs rather than grids, so
`j`/`k` picks one and `h`/`l` turns it straight away; `Enter` still holds, and
holding is what stops `j`/`k` walking off the control being turned. Beside
the knobs, where the pane is wide enough: the compressor's curve with a dot
where the input is hitting it, its gain reduction and the last few seconds
of it; the delay's repeats; a sketch of the reverb's decay.

**Tune's panel** adds its note strip as the last row: `n` goes to it and
back (or `j` past the last knob), `h`/`l` walks C to B, `H`/`L` jumps to C
or B, `Enter` turns the note free (left alone), out (the next note
nearest instead) or on, and `Backspace` gives it back to the song; `r`
learns it from notes played on the keyboard (`-- LEARN --`, `Enter` keeps,
`Esc` cancels). After `key`, `from` says where played notes come from —
`Enter` opens the list, as a sidechain's source does — and `rest` what the
voice does with none held. Beside the knobs, where the pane is wide, the
voice's pitch against the notes it may land on. See [Tune](mixing-and-effects.md#tune--auto-tune-that-follows-your-song).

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
[Device faces](automation.md#device-faces--see-the-sound-eight-knobs-at-a-time-v)); `v`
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
| `"` | The clip's pattern, to change (or a pattern for it) — see [Pattern lanes](pattern-lanes.md) |
| `c` | On a pattern clip: print it to notes, to edit by hand (its greyed notes refuse edits until then) |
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

### Piano Roll — Edit Mode (Space+e)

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

### Quantize (Space+q)

Opens the quantize card over the right of the roll, for the highlighted notes or, with none, the whole clip. `Q` in the roll quantizes straight away with the card's last settings.

| Key | Action |
|-----|--------|
| `j` / `k` | Move between rows (grid, swing, strength, ends, apply) |
| `h` / `l` | Change the row; `H` / `L` by more (strength by 25, swing to the next MPC step) |
| `Enter` | Keep it, from any row |
| `Esc` | Put the notes back as they were |
| `Space` | Play or stop, to hear it |

Strength runs from 0% to 100%. At 100% notes land exactly on the grid; below that they move part of the way, so you can tighten a performance without flattening its feel. Each note remembers where it was played, so quantizing again at another strength works from your playing, and 0% gives the take back. Quantize is a single undoable action — `u` restores the original positions.

### Pitch editing — `-- PITCH --` (Enter on an audio clip's panel)

A recorded take's notes on the key grid. See [Pitch editing](mixing-and-effects.md#pitch-editing--fix-a-recorded-vocal-note-by-note).

| Key | Action |
|-----|--------|
| `h` / `l` · `H` / `L` | The note before / after · widen the notes picked |
| `j` / `k` | Move the notes picked a semitone (folded with `f`: to the song's next note) |
| `{` / `}` · `,` / `.` · `<` / `>` | An octave · 5 cents · 25 cents |
| `f` · `F` | Fold `j`/`k` to the song's notes · fit the notes picked onto them |
| `Q` | The correct card: aim (chords, key, semitones), amount, drift; `Enter` keeps, `Esc` puts back |
| `~` · `o` | Drift kept → half → flat · formant kept or moving with the pitch |
| `t` · `g` | Cut the note (`h`/`l` place the cut, `H`/`L` a beat, `Enter` cuts) · join notes |
| `y` · `p` · `P` | Copy a note's treatment · paste it · paste with its move |
| `Backspace` · `X` | The notes picked back as sung · every note (asks) |
| `r` | Set the song key to the key the take sounds in (asks) |
| `Esc` / `q` | Back to the clip's panel |
| mouse | Click a note to pick it (Shift widens); drag it up or down a semitone a row |

### Export panel — Space then small b

Opens the export panel on `▶ export`. See [Export](import-export.md#export--the-song-as-a-file).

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
| `y` / `x` (or `d`) | Copy / cut what is between the markers, on every track (notes cut at the brace's end) |
| `p` / `P` | Stamp (replace) / layer the copied section at the brace |
| `D` | Duplicate the section right after itself, the brace onto the copy — `D D D` repeats it |
| `2`–`9`… | Type a number first to repeat the next key: `8L`, `4p`, `3D` |
| `z` | Zoom the lanes to fit the brace |
| `Enter` | Enable/disable loop |
| `Esc` | Exit loop editor |

The brace closes down to a thirty-second at the smallest. With the mouse,
on the bar numbers over the lanes: drag to draw a brace, drag its ends or
its middle (on the lanes' grid, which follows the zoom — zoom in and it
reaches a sixteenth; `Alt` for free), click it for these keys, double-click
it for loop on/off, right-click it for copy, cut, paste, paste layered and
duplicate. A click off the brace puts the playhead there, and the wheel
over the bar numbers zooms the lanes.
See [Loop a small part, copy it, make a fill](arranging.md#loop-a-small-part-copy-it-make-a-fill).

### Ruler (Space+t)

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
| `v` | Hold the boundary here for `h`/`l` to move — the music stays · `Enter` or `Esc` puts it down |
| `J` / `K` | Swap it with the next / previous section — its notes, tempo changes, signatures and chords go with it |
| `y` / `p` | Copy the section with its music / stamp it at the cursor (asks before replacing) — a section travels whole, ringing notes and all |
| `e` | The song ends on this bar · `e` again takes the mark away |

### Transport (Space+1)

| Key | Action |
|-----|--------|
| `h` / `l` | Navigate transport elements |
| `Enter` | Select element (BPM editing, etc.) — on `keep`, the same as `Space` then capital `K` |
| `Enter` on `key` | Lock the song key (`-- KEY --`): `h`/`l` tonic, `j`/`k` scale or `off`, `Enter`/`Esc` done — one undo step |
| `Enter` on `cnt` | Count-in: off → 1 → 2 → 4 bars, the same as `Space` then capital `C` |
| `Enter` on `punch` | Punch: off → 1 → 2 → 0 bars of pre-roll, the same as `Space` `\|` |
| `+` / `-` | Adjust BPM |

### Audio and MIDI setup (Space+g)

The audio tab:

| Key | Action |
|-----|--------|
| `j` / `k` | Move between the rows |
| `Enter` | Do the row's job: pick the input or output, the test tone, the cue, rescan plugins |
| `i` / `O` | Pick the input device / the output device |
| `h` / `l` | Nudge the latency · `H` / `L` by 10 ms |
| `t` | Test tone on / off |
| `o` | Where the cue (headphones) goes |
| `s` | Scan for plugins again |
| `Tab` | The MIDI tab |
| `Esc` | Close |

The MIDI tab:

| Key | Action |
|-----|--------|
| `j` / `k` | Pick a MIDI port |
| `Enter` | Clock out to that port: off, while playing, or always |
| `h` / `l` | Nudge that port's clock offset · `H` / `L` by a millisecond |
| `f` | Follow a clock: Phosphor's own, then each MIDI input in turn — the tempo reads `ext:121.4` |
| `F` | Straight back to Phosphor's own tempo (it offers to keep the master's) |
| `[` / `]` | The followed input's sync delay, half a millisecond at a time · `{` / `}` by 5 ms |
| `Tab` | Back to the audio tab |

While following, `R` with the master stopped arms recording for its start,
and play joins it on the next bar. See
[Following a clock](live-performance.md#following-a-clock--play-in-time-with-your-gear).

### Window version (`phosphor --gui`)

The window keeps only a few keys for itself; every other key is the
terminal's. See [Window version](setup.md#window-version-optional).

| Mac | Windows and Linux | Action |
|-----|-------------------|--------|
| `Cmd+=` / `Cmd+-` | `Ctrl+Shift+=` / `Ctrl+Shift+-` | Text bigger / smaller |
| `Cmd+0` | `Ctrl+Shift+0` | Text back to its first size |
| `Cmd+G` | `Ctrl+Shift+G` | The glow: full, soft, off |
| `Cmd+Shift+V` | `Ctrl+Shift+V` or `Shift+Insert` | Paste text from the clipboard |
| the green button | `F11` | Fill the screen |
| `Cmd+Q` / `Cmd+W` | closing the window | Quit — asking about unsaved changes, as quitting always does |
| `Space` `*` | `Space` `*` | Motion in the window — its own setting, apart from the terminal's |

---

See also: [Shortcuts, A to Z](keys-a-to-z.md) · [Editing clips and notes](editing.md) · [Saving, undo and your files](saving-and-undo.md) · [Mixing and effects](mixing-and-effects.md)
