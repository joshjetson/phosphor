# Playing live

[Phosphor](../README.md) › Playing live · [All the docs](../README.md#all-the-docs)

This page is for playing with other gear and on stage: sending notes and clock to hardware synths and
drum machines, splitting your sounds across one keyboard, seeing another track's keys while you play,
launching and mixing loops in the playground, and the optional Phosphor Deck controller.

**On this page**

- [Playing your hardware synths — MIDI out](#playing-your-hardware-synths--midi-out)
- [MIDI clock — drum machines in time](#midi-clock--drum-machines-in-time)
- [Following a clock — play in time with your gear](#following-a-clock--play-in-time-with-your-gear)
- [Dream Synth — your sounds, split across the keys](#dream-synth--your-sounds-split-across-the-keys)
- [Wingman: see another track's keys while you play](#wingman-see-another-tracks-keys-while-you-play)
- [The playground — launch loops, mix two decks (Space+x)](#the-playground--launch-loops-mix-two-decks-spacex)
  - [Getting started](#getting-started)
  - [Lay out your circles](#lay-out-your-circles)
  - [Chains — a set that plays itself](#chains--a-set-that-plays-itself)
  - [Beat one, and a nudge](#beat-one-and-a-nudge)
  - [Effects on a loop](#effects-on-a-loop)
  - [Record the set](#record-the-set)
  - [Hear the next one in your headphones first](#hear-the-next-one-in-your-headphones-first)
  - [Keys in the playground](#keys-in-the-playground)
- [The Phosphor Deck — an optional controller](#the-phosphor-deck--an-optional-controller)

---

## Playing your hardware synths — MIDI out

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

## MIDI clock — drum machines in time

`Space+g`, then `Tab` for the **MIDI** tab, lists your MIDI outputs. `j`/`k`
to one and `Enter` to choose when it gets the clock: **off**, **while
playing**, or **always** (also while stopped, so a synth's tempo-synced
LFO and delay keep time). `h`/`l` move its offset by 0.1 ms (`H`/`L` by
1 ms) for a box that follows a little late. Playing from bar 1 sends Start;
from anywhere else, the song position and Continue. The clock follows tempo
changes, and each time a loop goes round or you jump while playing it tells
the drum machine where the song went (Stop, the position, Continue), so a
three-bar loop or one from bar 5 keeps the machine on the right bar. These
settings are kept for this computer, not in the song.

## Following a clock — play in time with your gear

Phosphor can follow another box's MIDI clock instead: a drum machine, a
hardware sequencer or another DAW sets the tempo and starts and stops the
song.

1. Connect the master's MIDI out to your computer (USB, or an interface).
   On the master, turn its clock out on.
2. `Space+g`, `Tab` for the **MIDI** tab. The top line says **sync
   internal**. Press `f` to follow your MIDI inputs one after another, and
   stop on the master's. Capital `F` goes straight back to internal.
3. Press play on the master. Phosphor plays from bar 1 with it — on the
   same downbeat, when the master's clock was already running.

While it follows, the tempo on the top bar reads `ext:121.4`, the
master's tempo. `+` and `-` don't change it; go back to internal for
that. When you do, and the master's tempo wasn't the song's, Phosphor asks
*use the master's tempo (121.4) for the song? y/n* — say yes to keep what
you recorded against the master in time. Start on the master plays from bar 1, Continue from where
Phosphor's playhead is, and a song position (some masters send one when
you pick a bar) moves the playhead there.

- **Your own play and stop.** Stop sits Phosphor out while the master keeps
  going. Play brings it back in on the next bar line, exactly where it
  would have been. With the master stopped, play says *press play there*.
- **Recording.** `R` arms recording, and the take starts when the master
  starts. There is no count-in: the master decides when the bar begins.
- **The cable comes out.** After a quarter of a second without clock the
  tempo reads `ext:121.4 lost` in red and the song plays on at that tempo.
  Plug it back in and it catches up with the master within a beat. Only
  the master's Stop stops the song.
- **Sync delay.** If Phosphor sounds a little early or late against the
  master — its own sound path is slow, or a long cable chain — `[` and `]`
  move Phosphor later or earlier by half a millisecond (`{` `}` by five).
  It's kept for each input.
- **No loops.** If Phosphor also sends its clock to the same device, that
  clock is held while following (its row says `held · synced`), so the
  two never chase each other. Your setting comes back when you go
  internal.

Phosphor keeps in step without you hearing it: the tempo moves by a hair
when it needs to, and recordings on audio tracks play straight through.
The song's own tempo changes wait until you go back to internal. The
choice is kept for this computer, by the input's name; if that input is
unplugged, the line shows it red, *gone*, and the song waits for its
clock.

---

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
- `hld` — `Enter` makes the layer hold: play a chord and let go, and it
  keeps sounding while your other hand plays. The next chord you play (with
  that layer's keys all up) replaces it; keys added while one is still down
  join it. `Enter` again lets it go, and so do stop and a patch change.
- `fx` — the layer's own effects and sends (see below).

The keyboard under the table shows each layer's zone; the keys you hold
light up. With the mouse, click the bank and patch rows (their ends step
them, as `h`/`l`) and any cell of the layer table; a double-click is
`Enter`.

**A layer's own effects and sends.** `Enter` on a layer's `fx` cell opens
its effects in the track's rack (`-- LAYER FX --`), with the same keys as a
track's: `a` picks an effect from the browser (up to three a layer),
`Enter` opens its panel, `b` bypasses, `[` `]` reorder, `d` removes, `y`/`p`
copy an effect to or from any track. Under the effects is a send row for
each return: `h`/`l` turn it 1%, `H`/`L` 10%, `d` turns it off. So the pad
can go into the reverb while the bass stays dry. A layer's send comes after
its own level and pan, and the track's fader and mute still apply to it.
Sends are kept by the return's letter, so a patch sends to A and B in any
song. `Esc` goes back to the layers; the `fx` cell then reads what the
layer has (`2·A`: two effects, sending to A). Plugins, the vocoder and the
effects that hold their sound back (pitch shifter, Tune, limiter, gate,
saturator, vintage sampler) stay on the track's own rack; the browser
shows them dimmed, with the reason. A track whose
layers send to a return can't be frozen or bounced in place; turn the
sends off first, or export the song. Editing the Dream library in
Phosphor 0.3.192 or older drops layer effects, sends and holds, so keep
every computer that shares it up to date.

**Favourites.** `*` on the patch row (or on the stage view) stars the
patch. It shows in your favourites (`Space` then capital `F`) and the
library (`Space` then capital `L`); `Enter` there puts it on the Dream track
you're on, or adds a Dream track playing it. A star follows the patch when
you rename it.

**On stage.** `[` and `]` step patches from any row, and notes you are
holding ring on through the change. A program change from your controller
picks patch N+1 in the bank (a bank select first picks the bank). Teach a
footswitch **next Dream patch** in the map (`Space` then small `c`), or
**Dream layer 1 hold** (to **4**) to hold a layer from your foot. `v` is the stage view:
the patch's name large, the next one, and every zone labelled (`HOLD` on a
layer that holds); `1`–`4` there toggle each layer's hold.

**Hardware synths.** `Enter` on a hardware layer's sound sets its port,
channel and program — sent whenever its patch is chosen. Freeze and
bounce can't hear hardware; record it on an audio track.

**Every song, and your songs safe.** Banks live in `<app dir>/dream.json`.
A song keeps its own copy of the patch it plays, so an old song always
sounds as it did. Change the patch in another song and this one says
*library has a newer version*: `U` takes it, `W` saves this song's version
over it (it asks). Every change undoes with `u` — and an undo never loses
a patch: if you delete a patch and its bank is then deleted (in another
Phosphor, say), `u` brings the bank back with the patch in it and tells
you so.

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

## The playground — launch loops, mix two decks (Space+x)

A screen of circles, each holding a loop: a wav or an mp3, or a clip from one
of your song's tracks (played live by that track's own instrument, so you can
play over it). Click a circle and it plays. Launch a second and you can mix
from one to the other, like a DJ with two decks.

Every loop follows the song's tempo and starts on the next bar, so they are
always in time with each other — no beat matching by hand.

### Getting started

1. Press `Space+x` (or click `playground` at the top left).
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

Each circle keeps its own effects — any built-in effect a track has, except
the four that hold the sound back more than a millisecond: the gate, the
limiter, the pitch shifter and Tune stay on tracks, where their delay is
kept in time (the browser shows them dimmed, with the reason). A vocoder on
a circle sings the loop as the robot. Plugins and MIDI effects stay on
tracks too. They belong to the loop, not the deck: whichever deck plays the circle plays it through them,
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

Change a knob while the loop plays and you hear it at once, and the
effect's panel shows the sound going through it, as on a track (`i` steps
it — see [See the sound go through an effect](mixing-and-effects.md#see-the-sound-go-through-an-effect-i)).
A circle with effects shows `fx` on its ring. A delay or a reverb rings on after the loop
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

The headphones need their own output. Press `Space+g` and set **cue**:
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
[`firmware/`](../firmware/README.md); its circuit board, ready to send to a board
house, is in [`hardware/deck-pcb/`](../hardware/deck-pcb/README.md).

**Its lights follow the screen.** Phosphor lights the deck's buttons to match
what is on: PLAY while the song plays, REC, OVERDUB, LOOP, CLICK and
COUNT-IN when they are on, the function target and track mode you picked,
and the eight track buttons — in SELECT the track you are on, in MUTE, SOLO
or ARM the tracks that are muted, soloed or armed, with a faint glow over
every column that has a track under it. On the step grid the pads show the
steps that are on (accents brightest) and where the pattern is playing; when
the pads play notes they light under your fingers as you hit them.

See also: [Setup: MIDI, keyboards, themes and settings](setup.md) · [Chords and scales](chords-and-scales.md) · [Instruments](instruments.md)
