# Recording

[Phosphor](../README.md) › Recording · [All the docs](../README.md#all-the-docs)

This page is about getting your playing into a song: a count-in before you start, keeping what you just played, recording a voice or a guitar on an audio track, sampling what your computer plays, smoothing clip edges with fades, and putting the best take together. Read it when you are ready to record.

**On this page**

- [Count-in — a bar of click before you record (Space+C)](#count-in--a-bar-of-click-before-you-record-spacec)
- [Keep what you just played (Space+K)](#keep-what-you-just-played-spacek)
- [Audio tracks — record a voice, a guitar, a mic](#audio-tracks--record-a-voice-a-guitar-a-mic)
  - [Choose your input and output (a mic on your interface)](#choose-your-input-and-output-a-mic-on-your-interface)
- [Sample from your browser — record what the computer plays](#sample-from-your-browser--record-what-the-computer-plays)
- [Fades and crossfades — smooth edges on audio clips (f)](#fades-and-crossfades--smooth-edges-on-audio-clips-f)
- [Comping and punching in — the best of every take (e, Space |)](#comping-and-punching-in--the-best-of-every-take-e-space-)
  - [Comping](#comping)
  - [Punching in — record only inside the brace](#punching-in--record-only-inside-the-brace)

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
  (`Space` then small `r`) and press play. The click counts the bars in, even with the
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
- Following a drum machine's clock? Then `R` arms recording and waits for
  the master to start — see
  [Following a clock](live-performance.md#following-a-clock--play-in-time-with-your-gear).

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
One `u` undoes it and `Ctrl+R` puts it back; pressing `Space` then capital `K` again never
keeps the same notes twice.

The transport row's `keep` cell lights in the track's colour when there is
something to keep. `Enter` on it does the same as `Space` then capital `K`, and `M` there
teaches it to a pad or button on your controller. It reaches back ten
minutes and forgets when you open a song. Notes played while Phosphor is
learning (a chord, a progression, a zone's root, a sampler source) or in
the practice room are not kept.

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
3. The recording lands as a clip with its waveform in it. **`Space+p`**
   plays it back.

**Loop passes are takes.** Recording over the loop again and again stacks
each pass on the same clip, the newest on top and playing. Lock the clip
(`h`/`l` to it, `Enter`) and **`[`** / **`]`** pick the take you want;
**`j`** / **`k`** turn the clip down or up a dB at a time; **`e`** opens a
row for each take, to put the best stretch of each together — see
[Comping and punching in](#comping-and-punching-in--the-best-of-every-take-e-space-).
Every take that lands is one `u` — and `u` while still recording throws
the pass you are in away and keeps rolling.

**Clip gain.** A clip turned up or down wears a small dB tag on its top
row, and so does the clip you have locked. Drag the tag up or down to
change it; double-click it for 0 dB. In the clip's view (`Space` then
`3`), `j`/`k` turn it a dB at a time and `Backspace` puts it back to
0 dB. Each change is one `u`.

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

**`Space+g` — audio setup** shows the input and output, the input's meters,
how late recordings arrive (measured by itself, every time) and a test
tone (`t`). If takes land a little early or late, `h`/`l` nudges them by a
millisecond (`H`/`L` by ten); the nudge is kept for this computer.

### Choose your input and output (a mic on your interface)

Phosphor starts on the computer's own settings. To record from your audio
interface instead — say a mic in input 1 of a Behringer UMC404HD — pick it:

1. **`Space+g`** opens the audio setup card.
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
  [Time-stretch](arranging.md#time-stretch--loops-follow-the-tempo).

---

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
3. Turn the loop off (**`Space` then small `l`**, then **`Enter`**) so it
   records one long take, and press **`R`**.
4. Play the video or the song in your browser. The meter on the track
   moves.
5. Press **`R`** again to stop. The take lands on the track.
6. On the clip, press **`C`**: the chop screen opens on what the clip plays.
   Choose how to cut it — by the hits it hears, into equal slices, or on
   the beat — then **`c`** (or `Enter` on a setting) lands the slices on a
   new sampler track under it, with a clip over the recording that plays them back in
   time — one `u` takes it all back, and `Esc` leaves nothing behind.
   See [Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads).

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

---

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
fade ends, locked or not: drag it sideways for its length and up or down
for its shape. Double-click a handle to open `-- FADES --` on that end. A
clip without fades still moves by any cell, corners included, as it always
has. Each drag is one `u`.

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
playhead reaches the brace. The record switch (`Space` then small `r`) and play obey the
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

---

See also: [Editing clips and notes](editing.md) · [Arranging a song](arranging.md) · [Import and export](import-export.md) · [Setup](setup.md) · [Troubleshooting](troubleshooting.md)
