# Arranging a song

[Phosphor](../README.md) › Arranging a song · [All the docs](../README.md#all-the-docs)

This page is about shaping a whole song: tempo changes and time signatures on the ruler, loops that follow the tempo, and sections, groups, freeze and bounce. Read it when your parts are down and you want to put the song together.

**On this page**

- [Tempo changes and time signatures — the ruler](#tempo-changes-and-time-signatures--the-ruler)
- [Time-stretch — loops follow the tempo](#time-stretch--loops-follow-the-tempo)
- [Loop a small part, copy it, make a fill](#loop-a-small-part-copy-it-make-a-fill)
- [Arranging — sections, groups, freeze](#arranging--sections-groups-freeze)
  - [Sections](#sections)
  - [Groups](#groups)
  - [Freeze](#freeze)
  - [Bounce — a track to audio](#bounce--a-track-to-audio)

---

## Tempo changes and time signatures — the ruler

The ruler is your song's timeline. Press **`Space+t`** and four rows open
above the tracks:

| Row | What it's for |
|---|---|
| **sections** | Name the parts of your song: intro, verse, chorus. See [Sections](#sections). |
| **tempo** | How fast the song plays, and where it speeds up or slows down. |
| **time sig** | How many beats are in a bar (4/4, 3/4, 6/8), and where that changes. |
| **chords** | The song's chords. Tracks that **follow** them play in those chords. See [Chord track](chords-and-scales.md#chord-track--chords-the-other-tracks-can-follow). |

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
  (press again for the next way of following). See [Chord track](chords-and-scales.md#chord-track--chords-the-other-tracks-can-follow).
- **The mouse:** click a row to put the cursor there (click a row's name on
  the left to pick that row and stay on the same bar). Double-click to type a
  value there (the same as `a`). Right-click for that row's menu. Clicking the
  bar numbers moves the cursor to that bar. Press a tempo change, a
  signature, a chord or a section's start and drag it along its row: it
  moves as `Enter` and `h`/`l` move it, and letting go puts it down, one
  `u`. Bar 1's tempo and signature stay put.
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

## Loop a small part, copy it, make a fill

The loop brace is the bar-number line over the lanes, and it is three
things at once: what loops, what you copy, and where a copy goes. It goes
down to a thirty-second.

1. **Loop a sixteenth.** Zoom in on the lanes (`z`) until the bar numbers
   show beats. Drag along the bar numbers over the sixteenth you want: a
   brace appears there and the loop turns on. Press play — that sixteenth
   repeats. Drag the brace's ends to change it; they land on the lanes'
   grid, which gets finer as you zoom in (`Alt`+drag, or snap off with
   `#`, goes free). The bar numbers show where it is, like `8.4.3-8.4.4`.
   From the keys: `Space` then small `l`, `g` to the 1/16 grid, then `h`/`l`
   and `H`/`L`.
2. **Copy it.** Click the brace (the bottom bar says `-- LOOP --`) and press
   `y`, or right-click it and choose **copy section**. Every track's music
   between the markers is copied: notes that start inside, cut at the
   brace's end, and recordings cut exactly at both edges.
3. **Stamp it.** Move the brace on (`j`/`k` a grid step, or drag it) and
   press `p`: the copy replaces what was there, and the brace jumps on by
   its own length, so `p p p` — or `4p` — lays copies back to back. `P`
   layers instead of replacing. Or right-click the bar numbers where you
   want it and choose **paste section here**.
4. **Join the pieces.** Stamped on an empty stretch, each copy is a clip
   of its own (stamped inside a clip, it joins that clip). Select them on a
   track (`L` widens the selection) and press `g` to make one clip of the
   fill — see [Joining clips](editing.md#joining-clips--several-clips-made-one-g).
5. **Repeat a whole part.** Put the brace round four bars and press `D`:
   they are copied right after themselves, replacing what was there, and
   the brace moves onto the copy, so `D D D` keeps going.

Every step is one `u`. Nothing after the stamp moves: a copy replaces, it
never pushes the song along.

**The brace with the mouse.** On the bar numbers over the lanes:

| Do this | And |
|---|---|
| Drag along an empty part | a new brace is drawn there, and the loop turns on |
| Drag an end of the brace | it moves that end, on the grid you can see |
| Drag the middle of the brace | it slides the brace |
| Click the brace | the loop editor takes the keys (`-- LOOP --`), so `y`, `p`, `D` work from there |
| Double-click the brace | the loop turns on or off |
| Click a bar number | the playhead goes there (at the next bar line while the song plays) |
| Right-click the brace | copy section, cut section, paste here, paste layered, duplicate after, loop on/off, brace on clip, whole song, zoom to brace, marker grid |
| Right-click off the brace | loop this bar, paste section here, add section here, song ends here, snap, grid |
| Wheel | zooms the lanes round the bar under the pointer (`Shift` + wheel scrolls along) |

The brace is never shorter than a thirty-second. Zoomed far out, its
ends land on whole bars; zoom in and they land on beats, then sixteenths.

**What happens to notes at the edges.** A copied loop takes the notes that
start inside it and cuts them at its end, so a stamp never drags a long
note past where it belongs. Pasting ends held notes only on the tracks it
lays notes on: a pad ringing through a drum fill keeps ringing. Whole
sections moved on the sections row (`J`/`K`, or `y` and `p` there) keep
their ringing notes, since a section is a whole part of the song.

**On time, however short.** A loop wraps exactly on time at any tempo and
any buffer size, so a sixteenth loop is a clean stutter, never a flam.

---

## Arranging — sections, groups, freeze

Three tools for shaping a whole song.

### Sections

Name the parts of your song — intro, verse, chorus — on the ruler, then
move them around with everything in them.

1. **`Space+t`** opens the ruler; **`k`** goes up to the **sections** row.
2. Walk to a bar with **`h`/`l`** and press **`a`**. It offers a name
   (intro, verse, chorus, bridge, outro, then "section 6"…): `Enter` takes
   it, or type your own. A section runs until the next one starts.
3. Now, with the cursor in a section:
   - **`J`** swaps it with the next section, **`K`** with the one before.
     Its notes, tempo changes, signatures, chords and name all move together, and
     the other section closes up behind it. One `u` puts it back.
     Notes travel whole, tails and all, so nothing rings off short.
   - **`v`** on the bar a section starts holds that start: `h`/`l` move
     it alone and the music stays where it is — for a section put on the
     wrong bar. `Enter` puts it down. With the mouse, press the start on
     the sections row and drag it.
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
- Notes left to [chance](editing.md#chance--notes-that-sometimes-play) are frozen as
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

See also: [Editing clips and notes](editing.md) · [Recording](recording.md) · [Chords and scales](chords-and-scales.md) · [Mixing and effects](mixing-and-effects.md) · [Import and export](import-export.md)
