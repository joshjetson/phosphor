# Editing clips and notes

[Phosphor](../README.md) › Editing clips and notes · [All the docs](../README.md#all-the-docs)

This page is about changing what you have already made: looping, linking, moving, snapping and cutting clips, and shaping the notes inside them in the piano roll. Read it when you want to tidy up a part or try a new idea on it.

**On this page**

- [Clip loop — a clip that repeats its start (o)](#clip-loop--a-clip-that-repeats-its-start-o)
- [Linked clips — one clip in several places (D, Y)](#linked-clips--one-clip-in-several-places-d-y)
- [Moving clips over other clips](#moving-clips-over-other-clips)
- [Snap — clips on the grid, or free (#)](#snap--clips-on-the-grid-or-free-)
- [Right-click menu — what you can do here (?)](#right-click-menu--what-you-can-do-here-)
- [Cutting clips — the razor (S, t)](#cutting-clips--the-razor-s-t)
- [Joining clips — several clips made one (g)](#joining-clips--several-clips-made-one-g)
- [Long clips in the piano roll — zoom, the strip, go to a bar (z, w, G)](#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g)
- [Chance — notes that sometimes play](#chance--notes-that-sometimes-play)
- [Velocity lane — how hard each note plays](#velocity-lane--how-hard-each-note-plays)
- [Note tools — quantize, swing, groove, legato, strum (Q, ;, ?)](#note-tools--quantize-swing-groove-legato-strum-q--)
- [Euclidean rhythms — spread hits evenly with one knob](#euclidean-rhythms--spread-hits-evenly-with-one-knob)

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
track's name, the bar numbers over the lanes, a knob or a number or a
picture's handle on an instrument or an effect, an effect's slot, or an
automation lane. A small menu opens at the pointer with what you can do
there. Each item shows its key, and does
exactly what that key does — same rules, same questions, one `u` to undo.
`?` opens the same menu from the keys, whatever your terminal does with
the mouse.

**iTerm2 needs one tick first.** As it comes, iTerm2 keeps right-clicks
(and two-finger clicks) for its own menu, so Phosphor never sees them.
Open **iTerm2 → Settings → Pointer → General** and tick **"Right click
reported to apps, does not open menu"**. Until then, Phosphor reminds you
on the bottom bar the first time you click in a session.

On a Mac, `Ctrl`+click opens the menu too (a `Ctrl`+drag still copies a
clip), if your terminal passes `Ctrl`+click on: in iTerm2 tick **"^-Click
reported to apps, does not open menu"** in the same place. Terminal.app
may keep both for its own menu; use `?` there. In tmux, `set -g mouse on`
passes them on. Over SSH, the `Ctrl`+click rule follows the computer
Phosphor runs on, not the one you type at: a Mac reaching a Linux box
keeps `Ctrl`+click for adding clips. If a right-click still does nothing,
see [Right-click does nothing](troubleshooting.md#right-click-does-nothing-iterm2-terminal-tmux).

| Right-click on | The menu |
|---|---|
| A clip | cut `^X`, copy `y`, paste after `p`, duplicate `d`, linked copy `D`, split here `t`, split at playhead `S`, join with next `g`, loop `o`, unlink `c`, fades `f`, fade to playhead `F`, chop to sampler… `C`, pattern… `"` (notes), open in clip view `Space 3`, snap `#`, grid ▸ `` ` ``, delete… `Space d` |
| Several clips | cut, copy, duplicate, join clips `g`, snap, grid ▸, delete clips… |
| An empty lane | paste here `p`, new clip here (double-click), snap `#`, grid ▸ |
| A track's name | rename `n`, duplicate track `D`, mute `m`, solo `s`, arm `r`, freeze `F`, bounce to audio `b`, bounce in place… `B`, group `g`, ungroup… `G` and fold `f` (a group's), effects (`Enter` on `fx`), delete track… `Space d` |
| A return's name | rename `n`, effects (`Enter` on `fx`), mute `m`, pre-fader sends (`Enter` on `pst`), add return `a`, delete return… `Space d` |
| The master's name | effects (`Enter` on `fx`), mute `m`, mono check (`Enter` on `mono`), add return `a`, open the mixer `Space 4` |
| A strip in the mixer (`Space 4`) | back to default `⌫`, EQ in or out `e`, low cut `LC`, copy EQ `y`, paste EQ `p`, mute `m`, solo `s`, arm `r`, rename `n`, effects (`Enter` on `fx`) |
| The bar numbers | loop this bar `Space l` (small l), paste section here `p`, add section here `a`, song ends here `e`, snap `#`, grid ▸ `` ` `` |
| The loop brace on the bar numbers | copy section `y`, cut section `x`, paste here `p`, paste layered `P`, duplicate after `D`, loop on/off `enter`, brace on clip `c`, whole song `a`, zoom to brace `z`, marker grid `g` |
| The ruler's tempo row (`Space t`) | tempo here… `a`, ramp to the next `r`, delete change… `d` |
| The ruler's time sig row | time sig here… `a`, delete change… `d` |
| The ruler's chords row | chord here… `a`, progression… `P`, track follows chords `f`, delete chord… `d` |
| An instrument's patch, or the bank over it | next bank `L`, previous bank `H`, next patch in bank `l`, previous patch in bank `h`, pick bank… (double-click: type its name, like `A2`), presets… `w`, save as preset… `W`, favourite on/off `*` |
| The strip over the piano roll | zoom in `z`, zoom out `Z`, whole clip or highlight `w`, go to bar… `G`, go to playhead `g`, previous clip `(`, next clip `)` |
| The piano roll's empty grid (or `?` in the roll) | quantize `Q`, quantize… `Space q`, played timing back, groove… `;`, octave up `}`, octave down `{`, fit to scale `F`, invert…, duplicate `D`, chop `t`, glue, legato `E`, reverse, strum…, overlaps…, humanize…, velocity…, select by… — see [Note tools](#note-tools--quantize-swing-groove-legato-strum-q--) |
| A take's row in the take lanes (`e`) | this take whole `w`, swipe from here `enter`, this take over the brace `t`, hear it alone `s`, print the comp `c`, delete take… `d` |
| An effect's slot in `[trk fx]` | open `enter`, bypass `b`, presets… `w`, save as preset… `W`, favourite on/off `*`, move earlier `[`, move later `]`, copy `y`, paste after `p`, delete… `d` |
| A knob, a number or a handle on an open effect | type a value… (double-click), learn a controller `M`, lfo on it `~`, presets… `w`, save as preset… `W`, favourite on/off `*`, bypass `b`, signal view `i`, face or panel `v` |
| An EQ band — its dot, its chip, one of its numbers | band on/off `o`, type a value… (double-click), learn a controller `M`, presets… `w`, save as preset… `W`, favourite on/off `*`, bypass `b`, signal view `i`, face or panel `v` |
| A knob, a row or a handle on an instrument | type a value… (double-click), learn a controller `M`, lfo on it `~`, presets… `w`, save as preset… `W`, favourite on/off `*`, face or panel `v` |

**An automation lane.** Right-click its empty ground (a right-click on a
point still deletes the point) or its name for the lane's own keys, at the
place you clicked:

- add a point here `a`, bend down `,`, bend up `.`, straighten `0`, hold to the next `` | ``
- copy points `y`, paste points `p`
- pick the control… `c`, lane before `[`, lane after `]`, play it again `⌫`
- clear the lane… `D` (asks)

Right-clicking a clip that isn't selected selects it. Right-clicking one of
several selected clips keeps them all. **Split here** cuts at the pointer,
on the razor's grid. **Paste here** pastes at the pointer, on the grid.
**New clip here** starts on the bar you clicked, as a double-click does —
a new clip is a phrase of whole bars. With snap off, split here and paste
here land exactly where you clicked.

On the bar numbers, **loop this bar** puts the loop brace on that bar,
turns the loop on and opens the brace's editor (`Space` then small `l`), so `h`/`l` and
`H`/`L` stretch it from there. **Add section here** and **song ends here**
open the ruler (`Space t`) on that bar and press its `a` or `e`. On the
ruler's own rows, a right-click first puts the cursor on that row and bar,
and each item is that row's key there; its sections row has the bar
numbers' menu. **Paste section here** stamps the section you copied with
the brace's `y` at the place you clicked, on the grid — the brace moves
there first and leapfrogs on, so right-click, `p`, and the next copy goes
after it.

On the loop brace itself, the menu is the loop editor's keys, for the
music of every track between its markers: **copy section**, **cut
section**, **paste here**, **paste layered**, **duplicate after** (a copy
right after it, the brace onto the copy), **loop** on or off, **brace on
clip**, **whole song**, **zoom to brace** and its **marker grid**. See
[Loop a small part, copy it, make a fill](arranging.md#loop-a-small-part-copy-it-make-a-fill).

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
   sixteenth. `S` always uses sixteenths, whatever grid the lanes are on:
   the playhead is a place you chose, and the sixteenth only tidies where
   a pause left it. The razor below follows the grid.

The right half is selected after a cut, so you can move the playhead on and
press `S` again. It works on a held clip too.

To cut with the mouse, turn on the razor: `t` on the tracks pane, or click
the `✂` left of the bar numbers. The bottom bar says `-- RAZOR --`.

- Move the mouse over a clip: a dotted line shows where a click will cut,
  snapped to the grid. Click to cut. Keep clicking to keep cutting.
- Or use the keys: a red line marks the cut. `h`/`l` move it one grid step,
  `H`/`L` a bar, `j`/`k` to another track, and `Enter` cuts.
- The razor steps on the lanes' grid (`` ` `` picks one). On **auto**, the
  grid follows the zoom: `z` zooms in for finer cuts (down to 1/32), `Z`
  zooms out.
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

## Joining clips — several clips made one (`g`)

The razor's other half: glue pieces back together, or make one clip of a
fill you stamped in sixteenths.

1. Select the track, `h`/`l` to the first clip.
2. `L` (capital L) widens the selection to the next clip; press it again
   for more. Or `Ctrl`+click them (`Shift`+click or `Option`+click on a
   Mac), or drag a box round them on an empty stretch of lane.
3. `g` — they become one clip, from the first one's start to the last
   one's end. The bar says `3 clips joined into clip 2 · 4 bars`.

Or right-click the selection and choose **join clips**. On a held clip
(`Enter`), `g` joins it with the next clip, and it stays held, so `g g g`
takes in one clip after another.

What a join keeps:

- Every note plays where it played. The stretches between the clips stay
  silent in the new clip.
- A note that was cut off by its clip's end stays cut off there.
- A looped clip is laid out as real notes first. A pattern clip's notes
  become ordinary notes. A linked copy leaves its group; its other copies
  stay linked.
- Clips that all swing with the same groove keep it. Clips with different
  grooves have each one's swing written into its notes, so they still
  sound the same.
- Recordings (audio clips) are rendered into one new recording of exactly
  what they play: their gain, fades, takes and time-stretch go into the
  sound. The track's effects, fader and sends stay live on it. This runs
  on its own with a progress line, `Esc` on the track's row cancels it,
  and the song must be saved first — the new recording lives beside it.
- One `u` gives the clips back.

It says no, and why, when the clips are on two tracks (`join works on one
track`), when notes and recordings are mixed, when only one clip is
selected, or when a clip you didn't select sits between them.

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

- **On a note:** open the clip, `Space+e` for edit mode, stand on the note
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
  only they change, so you can shape one voice of a chord. The wheel on a
  column nudges it louder or softer (as `k`/`j`), and a right-click puts
  it back to the default (as `d`).

`[`/`]` switch the same lane to the mod wheel, pitch bend or aftertouch
(see Controller lanes in [Shortcuts, A to Z](keys-a-to-z.md)). Each ride of the keys, each drag and each ramp is one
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

See also: [Recording](recording.md) · [Arranging a song](arranging.md) · [Automation](automation.md) · [Chords and scales](chords-and-scales.md)
