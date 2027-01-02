# Shortcuts, A to Z

[Phosphor](../README.md) › Shortcuts, A to Z · [All the docs](../README.md#all-the-docs)

Every shortcut in Phosphor, listed by what you want to do, from A to Z. Use it to look up a key
when you know the job but not the key.

How keys are written in these docs: `Space+t` means press `Space`, let go,
then press `t`. Letters are small unless they are written as capitals:
`Space+K` is a capital K. Where a small and a capital letter do different
things after `Space`, the docs spell it out — "`Space` then small `l`" is
the loop, "`Space` then capital `L`" the library.

**On this page**

- [Shortcuts, A to Z](#shortcuts-a-to-z)

---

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
[Adding a track](getting-started.md#adding-a-track--space-then-small-a) and
[Audio tracks](recording.md#audio-tracks--record-a-voice-a-guitar-a-mic).

**Add an effect** — Select the track, then `h`/`l` to its `fx` cell and
`Enter`: the effects browser opens (or `a` from inside the `[trk fx]`
tab). `h`/`l` between its sections and the list, `j`/`k` to choose, `/` to
search, `Enter` adds it; `*` stars an effect, `1`–`4` add a recent one, and
`w` on an effect lists its presets under it, so `Enter` adds it with one
(see Effect presets). Effects that can't go on this track are greyed, with
the reason. The MIDI effects section holds `chord`,
`chordulator`, `tonnetz` and `arp`, which transform notes before the
instrument, and `wingman`, which lights another track's keys on the roll.
See [the effects browser](mixing-and-effects.md#adding-an-effect--the-effects-browser).

**Arm for recording** — Select the track (arming and selecting go together:
MIDI records onto the *selected* track), then press `r`. The dot glows
bright when the track will really receive notes, dim when it's armed but
not selected.

**Arpeggiator** — Add `arp · midi` (see Add an effect). To reach its knobs:
`Space+3`, `Tab` until `[trk fx]`, `j`/`k` onto the arp row, `Enter`. Then
`j`/`k` picks a knob, `h`/`l` turns it, `1`–`4` load instant feels (rhodes
8ths, dilla 16ths, wide updown, chord pulse), `Esc` backs out. The latch
knob keeps a chord running after your hands lift.

**Audio setup** — `Space+g` from anywhere: the input and output, the
input's meters, the measured latency, `h`/`l` to nudge it, `t` for a test
tone, `o` for where the cue (headphones) goes, `Tab` for the MIDI tab
(the MIDI clock), `Esc` to close. `j`/`k` a row and `Enter` on **input**
or **output** (or `i` / `O`) lists the devices to choose from — see
[Choose your input and output](recording.md#choose-your-input-and-output-a-mic-on-your-interface).

**Audio track (record a voice or a guitar)** — `Space` then small `a`, the **Tracks**
family, `Enter` on **Audio track**, then `R` to record and `R` to stop. Loop passes stack as takes: lock the
clip and `[`/`]` pick one, `j`/`k` set its gain, `Backspace` puts it back
to 0 dB. `Enter` on `in1` picks the
input, `i` turns monitoring on and off. Full section:
[Audio tracks](recording.md#audio-tracks--record-a-voice-a-guitar-a-mic).

**Automation** — Knobs moving over the whole song — a fader ride, a filter
sweep, a send swell, a plugin's knob — are drawn on the tracks pane:
`Space+2`, `A` shows the lanes, `j` onto one, `Enter`, then `h`/`l` and
`k`/`j` draw; `a` adds a point, `Enter` holds one, `H`/`L` jump to the
point before or after; `,`/`.` bend a segment and `0` straightens it, `|`
makes it a step; `d` deletes a point, `D` clears the lane (it asks),
`y`/`p` copy points; `c` picks the control, `[`/`]` the lane before or
after; `Backspace` plays a lane you overrode again. With the mouse, click
to add a point, drag one to move it, or drag the line between two points
up or down to bend it. `Space` then capital `R` (or the orange `auto` on the
transport) plays lanes you overrode by turning their knob. To record a
ride instead of drawing it, `Space` then capital `A` arms the transport's
`write` cell; play and turn the knob (`Space` then capital `W` picks touch
or latch). Full section:
[Automation lanes](automation.md#automation-lanes--knobs-moving-over-the-song-a).

**Bounce a track to audio** — Save the song, then in the tracks pane stand
on the track and press `b` (or `Enter` on **bounce** in the `Space` menu): a
new audio track under it plays its sound, and the original is muted. On a
clip, `b` bounces only the clips picked. Capital `B` replaces the track
with its audio (it asks). `u` undoes. Full section:
[Bounce](arranging.md#bounce--a-track-to-audio).

**Chain loops (a set that plays itself)** — In the playground (`Space+x`):
`L` on a circle, walk to the next, `Enter` — or drag from a circle's `○` to
the next with the mouse. A wire shows each link. Linked circles mix into each
other on their own; `t` sets how, `E` previews it in your headphones. See
[The playground](live-performance.md#the-playground--launch-loops-mix-two-decks-spacex).

**Chance** — A note or a step that only sometimes plays. Edit mode
(`Space+e`) on a note, or the step grid on a step: `%` steps it down
100 → 90 → 75 → 50 → 25 → 10 → 100. The step panel has a `chance` knob too.
Full section: [Chance](editing.md#chance--notes-that-sometimes-play).

**Chop a recording** — On a sampler's pad map, `c` chops the sound on the
pad under the caret, or `C` picks a file from `samples/` to chop; on a clip
in the tracks pane, `C` chops what the clip plays — a clip of notes played
through its instrument first — onto a new sampler track under it, with a
clip that replays it (auto chop; also in the effects browser's Audio
processing and the Space menu). Pick how it cuts (`listen: low · kicks`
cuts from kick to kick, `pitch · chord changes` where the chords change),
`Enter` on a setting or `c` lands one slice per key from C2 up, `u` takes
it back. A chop never overwrites a sound. Full sections:
[Chop](sampler-and-drums.md#chop--cut-a-recording-across-the-keys--c),
[Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads).

**Chord device** — Add `chord · midi` (see Add an effect), then open its
panel exactly like the arpeggiator's: `Space+3`, `Tab` to `[trk fx]`,
`j`/`k` to the chord row, `Enter`. Knobs set the key, scale, color
(triad → 7th → 9th → lush) and voicing; below the split (C4) one key on
your controller plays that degree's whole chord, above it the keyboard
plays normally. Press `e` in this panel for your own progressions (see
Progressions). Its `key` knob set to *chord track* plays in the chord
track's chord instead.

**Chord track** — `Space+t`, `j` `j` to the chords row: `a` types a chord
(`Cm7`, `C/E`, `N.C.`), `r` learns one from the keyboard (`Enter` takes
it), `P` puts in a saved progression, `Enter` holds a chord for `h`/`l`
(move) and `H`/`L` (its end), `d` deletes, `y`/`p` copy, `f` makes the
track you're on follow them. Full section:
[Chord track](chords-and-scales.md#chord-track--chords-the-other-tracks-can-follow).

**Chordulator** — Add `chordulator · midi` (see Add an effect). Play a chord
below C4 with your left hand, and your right hand's notes move to the nearest
note that fits it. Its panel names the chord you hold. Knobs: `split`, `fit`
(scale / chords), `left` (sounds / silent), `hold`. `y`/`p` on a MIDI effect
in `[trk fx]` copies it to another track. Full section:
[Chordulator](chords-and-scales.md#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss).

**Chorus, flanger, doubler** — Select the track, `h`/`l` to its `fx` cell,
`Enter`, `j`/`k` to *time processor 1*, `Enter`. `Enter` on its slot opens
the knobs; `h`/`l` on the top row steps through fourteen sounds. Full
section: [Time Processor 1](mixing-and-effects.md#time-processor-1--chorus-flanger-doubler).

**Clip loop** — Select the track, `h`/`l` to a clip of notes, `Enter` to
hold it, `o`: the clip loops as long as it is, and `Shift+L` then stretches
it with the start repeating. `o` again stops the loop. Full section:
[Clip loop](editing.md#clip-loop--a-clip-that-repeats-its-start-o).

**Clip gain (audio clips)** — Lock an audio clip (`Enter`): `j`/`k` turn
its gain down or up 1 dB. In its clip view (`Space+3`) `j`/`k` do the same
and `Backspace` puts it back to 0 dB. On the lanes, drag the clip's gain
tag up or down, and double-click it for 0 dB.

**Clip snap and the magnet** — In the tracks pane, `#` (or `Space` `#`)
turns snap on or off for clips. On, they step on the grid and an edge near
another clip, the playhead or the loop brace is pulled onto it. Off, the
ruler says **snap off** and clips go exactly where you put them. `` ` ``
steps the grid — auto, bar, 1/2, beat, 1/8, 1/16, 1/32, 1/4T, 1/8T,
1/16T — and `Space` `` ` `` (or **grid ▸** on the right-click menu) lists
them. See
[Snap](editing.md#snap--clips-on-the-grid-or-free-).

**Clips (move, stretch, trim)** — Select the track, `h`/`l` along to its
clips, and on a clip press `Enter` to lock it. Now `h`/`l` moves it (past
other clips too — see [Moving clips](editing.md#moving-clips-over-other-clips)),
`J`/`K` takes it to another track, `Shift+H/L` stretches its right edge,
`Ctrl+H/L` trims its left, `d` duplicates it, `Esc` releases. Shrinking
hides notes rather than deleting — stretch back out and they return.

**Comp (the best bar of every take)** — Loop-record an audio track a few
times, lock the clip (`Enter`), press `e`: a row for each take opens under
the track. `j`/`k` pick a take, `Enter`, `h`/`l`, `Enter` swipe it in,
`t` puts it over the brace, `c` prints the comp. See
[Comping and punching in](recording.md#comping-and-punching-in--the-best-of-every-take-e-space-).

**Controller lanes** — Open the piano roll, press `A`: a lane opens under the
notes and takes the keys. It opens on velocity; `[`/`]` switch to the
controllers (mod, bend, aftertouch) and, last, `poly at` — the pressure of
the note on the cursor's row. `k`/`j` draw the value up/down
(`K`/`J` bigger), `h`/`l` walk columns, `r` fills a straight ramp back to
your last point, `d` clears a point, `Esc` closes the lane. Click a column
to set it, drag across to draw. Wheels you *play* while recording are
captured automatically; `X` in the piano roll erases a clip's recorded
controllers and its notes' key pressure.

**Copy a clip** — Lock the clip as above (or just stand on it), `y` yanks
it, `p` pastes it after the current clip, `P` pastes onto *another* track
at the same bars, and `p` on a track's name pastes at the playhead. A paste
covers what is there, as a move does.

**Copy a CS-80 channel** — Select the CS-80's track, `Space+3`, `Tab` until
`[inst]`, `]` to a channel page (`I VCO` … `II TOUCH`). `y` copies the whole
channel, `]` or `o` to the other channel, `p` pastes it there; `u` undoes.
`o` alone jumps to the same control on the other channel. See
[The CS-80](instruments.md#the-cs-80).

**Copy a sampler pad** — On a sampler's pad map, `y` copies the pad under the
caret with every sound and setting, `h`/`l` (or play a key) to another pad,
`p` pastes — replacing what was there. `Y` copies one sound instead, and `p`
adds it to the pad. Works across sampler tracks; `u` undoes a paste.

**Copy an arrangement** — Select the track, `h`/`l` to its *label* cell,
`y` yanks every clip on the track. Then select the destination track,
`h`/`l` to its label, `P` lays the whole arrangement at the same bars —
the layering move.

**Copy an effect or a whole chain** — In a rack, `y` on an effect and `p`
on another strip pastes it after the cursor; `Y` and `P` copy and put down
the whole chain, asking before it replaces one. Tracks, returns, groups and
the master all take them.

**Copy, cut and paste the usual way** — `Ctrl+C`, `Ctrl+X` and `Ctrl+V`
work wherever `y` and `p` do, and do the same; `Ctrl+Z` undoes, `Ctrl+Y`
redoes. `Ctrl` works on a Mac too; `Cmd` needs a terminal profile. See
[Copy and paste the usual way](getting-started.md#copy-and-paste-the-usual-way--ctrlc-ctrlv).

**Copy the loop section** — See Loop: the brace copies and stamps sections,
every track at once — `y`, `p`, `D`, or right-click the brace on the bar numbers.

**Count-in** — `Space` then capital `C`, or click the `cnt` cell beside `click` on the
transport: off → 1 → 2 → 4 bars (a right-click steps back). Then `R`, or
arm recording (`Space` then small `r`) and press play (`Space+p`): the bars click down
before the take rolls. `Esc` or any transport key cancels mid-count. See
[Count-in](recording.md#count-in--a-bar-of-click-before-you-record-spacec).

**Delete** — `Space+d` deletes whatever is selected — track or clip — with
a y/n confirmation. Inside modes, `d` deletes the thing under the cursor:
a note in edit mode, an effect in the chain, a chord row in the
progression editor, a sound on a sampler pad.

**Downbeat (where beat one is in a file)** — In the playground, `g` on a
file's circle: `h`/`l` move beat one 5 ms, `H`/`L` a beat, `G` guesses it
again, `Enter` keeps it. See
[The playground](live-performance.md#the-playground--launch-loops-mix-two-decks-spacex).

**Draw an LFO's shape (Wavetable)** — Select the Wavetable's track,
`Space+3`, `Tab` until `[inst]`, `v` for the panel, `]` to an LFO's page,
`e`: `h`/`l` pick a point, `Enter` holds it and `h`/`l`/`j`/`k` move it,
`,`/`.` bend the line, `a` adds and `d` deletes a point, `Esc` to finish.
See [The Wavetable](instruments.md#the-wavetable).

**Dream Synth (split and layer your sounds)** — `Space` then small `a`,
**Synths**, **Dream Synth** (under *your own*). On its `[inst]` tab: `a` on
the bank row makes a bank, on the patch row a patch, on a layer row a layer
from your favourites, any synth or **External synth**. `h`/`l` walk the
layer's columns, `Enter` holds one (keys: `h`/`l` low edge, `H`/`L` high
edge), `r` learns a zone from two keys, `[`/`]` step patches, `v` is the
stage view. A program change from your controller picks patch N+1.
`Enter` on a layer's `hld` cell makes it hold its chord till the next
(`1`–`4` on the stage view, or a MIDI button you learn, do the same);
`Enter` on its `fx` cell opens its own effects and sends in the track's
rack (`a` adds, `h`/`l` on a send row, `Esc` back). `*` on the patch row
stars the patch for `Space` then capital `F`. Full section:
[Dream Synth](live-performance.md#dream-synth--your-sounds-split-across-the-keys).

**Duplicate a track** — Select the track, press `D` (capital). Instrument,
panel, effects, mix and clips all copy to a fresh track directly below,
unarmed. One `u` removes it.

**Duplicate notes** — Open the piano roll, highlight the notes (`H`/`L`),
press `D` (or `Ctrl+D`): a copy right after them, the highlight on the
copy, so `D` again makes another. See
[Note tools](editing.md#note-tools--quantize-swing-groove-legato-strum-q--).

**Edit notes** — Open the piano roll, then `Space+e`. The cursor now hops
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
and delay open on their face — see Faces. On the EQ, `o` switches the band
under the cursor on or off, and turning an off band switches it on. `i` on
any effect's panel steps what it shows of the sound going through it — in
and out, out alone, or off.

**End of the song** — `Space+t`, `k` to the sections row, walk to the bar,
`e`. Exports, freezes and the whole-song brace stop there; `e` again on the
same bar takes the mark away.

**Euclidean rhythms** — Open a sequencer's grid, `j` down to the row's
panel, `h`/`l` to `hits`, `Enter`: `h`/`l` spread one hit fewer or more
evenly over the pattern. `rot` beside it, or `<`/`>` on the grid, turns the
row a step. See [Euclidean rhythms](editing.md#euclidean-rhythms--spread-hits-evenly-with-one-knob).

**Export (the song as a file)** — `Space` then small `b` from anywhere, then `Enter`:
the song goes to `~/Music/Phosphor/<song name>.wav`. `j`/`k` picks a row,
`h`/`l` changes it — the whole song or the loop brace, WAV or MP3 or both
or MIDI, the rate — and `Enter` on `to` picks the folder and name. `Esc`
cancels a running export. Full section: [Export](import-export.md#export--the-song-as-a-file).

**External synth (MIDI out)** — `Space` then small `a`, **Tracks**,
**External synth (MIDI out)**. On its `[inst]` tab `Enter` on **port**
picks the synth's MIDI port; `j`/`k` and `h`/`l` set channel, bank,
program and latency. Full section:
[Hardware synths](live-performance.md#playing-your-hardware-synths--midi-out).

**Faces (a device's picture and eight knobs)** — Select the track, `Space+3`,
`Tab` until `[inst]` — or open an effect from `[trk fx]`. `j`/`k` picks a
knob, `h`/`l` turns it (`H`/`L` bigger), `[`/`]` pages, `Enter` types a
value, `{`/`}` the device before or after, `v` swaps to the full panel and
back.

**Fades and crossfades (audio clips)** — Select the track, `h`/`l` to an
audio clip, `Enter` to lock it, `f`: the `-- FADES --` mode. `h`/`l` set
the fade-in, `H`/`L` the fade-out, `j`/`k` the shape, `x` crosses with the
clip it butts, `Backspace` clears, `Esc` is done. `F` (on the locked clip)
fades to the playhead. Or, on the locked clip, drag its top corner. See
[Fades and crossfades](recording.md#fades-and-crossfades--smooth-edges-on-audio-clips-f).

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

**Fit notes to the key** — Open the piano roll, highlight the notes (or
none, for the whole clip), press `F`: each to the nearest note of the key,
or of the chord on the chord track where it starts.

**Fold the piano roll to the key** — Open the piano roll, press `f`: only
the song key's notes keep a row (and any row that holds a note, named in
red). `f` again unfolds. Needs a key — see Key.

**Follow the chords** — Select an instrument track, `h`/`l` to the cell
after the arm switch (`fol`), `Enter` steps off → scale → chords →
voicing. `c` on the `[trk fx]` tab prints the followed notes into the clip.

**Freeze a track** — Save the song, then in the tracks pane stand on the
track and press `F`; `Esc` on its row while it renders asks whether to cancel. The row says `frz`.
`F` again (or `u`) unfreezes.

**Glow (window version)** — In `phosphor --gui`, Cmd+G on a Mac
(Ctrl+Shift+G on Windows and Linux) steps the neon glow: full, soft, off.
The terminal has no glow. See Window version.

**Go to a bar (piano roll)** — Open the piano roll, press `G`, type the
bar number (the song's, as on the transport), `Enter`. See
[Long clips](editing.md#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

**Grid and snap** — Select the track, `Space+3`, `Tab` until `[settings]`:
`j`/`k` between grid, snap, default velocity and record quantize; `h`/`l`
change each. In the piano roll itself, `#` turns its snap on or off. The
loop brace's own grid is `g` inside the loop editor (see Loop).

**Groove (swing a clip)** — Open the piano roll, press `;`: swing on 1/16
or 1/8 and a push in milliseconds; the clip plays it, the notes stay put.
`c` in the card writes it into the notes.

**Group tracks** — In the tracks pane, `Shift+J`/`Shift+K` select a run of
tracks, `g` groups them under one fader, `f` folds the group, `G` ungroups.

**Help** — `Space+h` from anywhere. `j`/`k` picks a topic, `Enter` opens
it, `Esc` closes.

**History** — `Space+z`: every undo step, newest first; `Enter` on one moves
the song there. Full section: [Undo history](saving-and-undo.md#undo-history--spacez).

**Humanize, strum, legato, glue, reverse, invert** — Open the piano roll,
highlight the notes, press `?` (or right-click the empty grid) for the
notes menu. Legato is `E` and chop is `t` straight from the roll.

**Import a MIDI file** — `Space+i` from anywhere: the list of `.mid` files,
`j`/`k` to pick, `Enter` to bring its tracks into the song at the playhead's
bar (`/` types a path). `u` takes the whole import back. `Space+o` on a
`.mid` opens it as a new song instead. Full section:
[MIDI files](import-export.md#midi-files--bring-a-song-in-send-one-out).

**Import a WAV or MP3** — `Space+i` from anywhere, or `I` on the tracks
pane: `Enter` on a `.wav` or `.mp3` lands it at the playhead, on the audio
track you are on or a new one below; or drop the file on the window. A
loop comes in synced to the tempo. A progress line shows while it reads;
`Esc` stops it. `u` takes it back. Full section:
[Import a WAV or MP3](import-export.md#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i).

**Jump** — In the piano roll, `g` jumps the cursor to the playhead's
column, landing on a sounding note. Digits `1`–`9` jump straight to a
numbered clip (selected track), column (piano roll), or step (sequencer).

**Join clips** — Select two or more clips on one track (`L` widens the
selection from the clip under the cursor) and press `g`, or right-click
them and choose **join clips**: one clip from the first one's start to the
last one's end, everything playing where it played, the gaps silent.
Recordings are rendered into one new recording. On a held clip, `g` joins
the next one. See [Joining clips](editing.md#joining-clips--several-clips-made-one-g).

**Jump to a section** — `'` then the section's number (`0` is the tenth),
from any pane: at the next bar while playing, at once when stopped. `Esc` cancels a jump that is waiting.

**Keep what you just played** — `Space` then capital `K`: what you just played,
recording or not, becomes a clip on the track you played it to — where you
played it, or at the playhead's bar when stopped. Always layers; one `u`
undoes it. See [Keep what you just played](recording.md#keep-what-you-just-played-spacek).

**Key (the song's key)** — `Space+1`, `l` to the `key` cell, `Enter`:
`h`/`l` move the key a semitone, `j`/`k` pick the scale (`off` is at the
top), `Enter` or `Esc` when done. Tracks that follow **scale** snap to it
wherever there's no chord. See [Song key](chords-and-scales.md#song-key--keep-every-note-in-the-scale).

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
[LFO](automation.md#lfo--a-knob-that-moves-by-itself-).

**Library (search every sound)** — `Space` then capital `L` from anywhere,
and type: every synth's patches, your presets, the kits, the effects'
sounds and your plugins, best match first, typos forgiven. `↑`/`↓` move,
`Enter` loads the sound here (or on a new track when it is another
instrument's), `Ctrl+T` always adds a track, `*` stars, `Tab` narrows,
`Esc` clears then closes. Full section:
[The library](sounds.md#the-library--search-every-sound-space-then-capital-l).

**Linked clips** — Select the track, `h`/`l` to a clip of notes, `Enter`
to hold it, `D`: a linked copy lands straight after it. Or `Y`, then `p` or
`P` somewhere else. Edit one and every copy changes. `c` on a held copy
prints it as a clip of its own. Full section:
[Linked clips](editing.md#linked-clips--one-clip-in-several-places-d-y).

**Load a sound onto a pad** — Open the pad map, put the caret on a pad —
`h`/`l` walk a key, `H`/`L` an octave, or just play the key on your
controller — and press `a`. A list of `<app dir>/samples/` opens: `j`/`k` to
a sound, `Enter` lands it. Type letters to narrow the list, `h` goes up a
folder, `Enter` on a folder walks into it, `Esc` cancels. If this session has
recorded takes, its own `<session>.samples/` folder is the first row. For a
file somewhere no list would show it, `/` swaps to a typed path — where a
bare name like `kick` still looks in `<app dir>/samples/` and tries `.wav`.
The sound lands as a new layer and the panel points at it. WAV files only, up
to ten minutes. See [Sampler](sampler-and-drums.md#sampler--a-sound-on-every-key).

**Long clips (piano roll)** — Open the piano roll: `z` / `Z` zoom, `w` the
whole clip, `G` a bar, `(` / `)` the track's previous / next clip; the
strip at the top is the whole clip to click and drag. See
[Long clips](editing.md#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

**Loop** — `Space` then small `l` (capital `L` is the library) from anywhere focuses the loop brace; `Enter` toggles
looping on/off. `h`/`l` move the start marker, `H`/`L` the end, and `g`
cycles the marker grid — bar → beat → 1/8 → 1/16 → 1/32 — so the brace can
close down to a single thirty-second. `j`/`k` slide the whole brace along the
song; `J`/`K` leap it by its own length. Then the scissors: `y` lifts
everything between the markers on every track, `x` (or `d`) cuts it (one `u` restores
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
visible as thirty-two bars; `z` zooms the lanes to fit it. `D` duplicates
the section right after itself and moves the brace onto the copy, so `D D D`
repeats it.

*With the mouse.* Drag along the bar numbers to draw a brace (the loop turns
on); drag its ends or its middle — they land on the lanes' grid, which gets
finer as you zoom in, down to a sixteenth and past; `Alt` held goes free.
Click the brace for its keys, double-click it for loop on/off, right-click it
for copy section, cut section, paste here, paste layered and duplicate after.
A click on the bar numbers off the brace puts the playhead there. See
[Loop a small part, copy it, make a fill](arranging.md#loop-a-small-part-copy-it-make-a-fill).

**Loop effects (effects on a playground circle)** — In the playground
(`Space+x`), put the cursor on a circle and press `Tab` (or click the `fx`
line under the circles): its rack opens, the same as a track's — `a` adds,
`Enter` opens an effect's knobs, `b`/`B` bypass one/all, `d` removes. `Tab`
goes back. The effects play wherever the loop plays, the cue included. See
[Effects on a loop](live-performance.md#effects-on-a-loop).

**Make the song loud (limiter)** — `Space+2`, `j` down to the master,
`Enter`, `l` to `fx`, `Enter`, `a`, `j`/`k` to *limiter*, `Enter`, then
`Enter` on its slot. `h`/`l` pushes the `gain`; `A` aims the song at
−14 LUFS; the last row, `listen`, hears it at matched loudness or only what
it takes. Full section:
[Limiter](mixing-and-effects.md#limiter--make-a-track-or-the-whole-song-loud-without-going-over).

**Make the synth talk (vocoder)** — Select a synth track, `h`/`l` to its
`fx` cell, `Enter`, `j`/`k` to *vocoder*, `Enter`, and `y` when it asks to
add a voice track. Put on headphones, sing into input 1 and play. Full
section: [Vocoder](mixing-and-effects.md#vocoder--plug-in-a-mic-and-make-the-synth-talk).

**Tune a vocal (auto-tune)** — Select the vocal's track, `h`/`l` to its
`fx` cell, `Enter`, `a`, *Pitch & voice*, *tune*, `Enter`. It follows the
chord track and the key by itself; `w` picks a sound (`robot` for the hard
snap); `n` opens the note strip, where `Enter` frees or takes out a note
and `Backspace` gives it back (a click on a note of the strip cycles it);
`r` learns the scale from notes you play. To play the melody it lands on,
`Enter` on `from` and pick the keyboard or a track; `rest` says what the
voice does when no note is held. Full section:
[Tune](mixing-and-effects.md#tune--auto-tune-that-follows-your-song).

**Master effects (an EQ, a limiter on the whole mix)** — `Space+2`, `j`
down to the master (row **M**), `Enter`, `l` to `fx`, `Enter`: its rack,
with the add menu on it. See
[Sends, returns and the master](mixing-and-effects.md#sends-returns-and-the-master) and the
[Limiter](mixing-and-effects.md#limiter--make-a-track-or-the-whole-song-loud-without-going-over).

**Master loudness (LUFS, true peak)** — Open the master's rack as above,
then `l` to its page: momentary, short-term and integrated LUFS and the
true peak. `Enter` there measures again from now.

**Meters** — Every track header has one, and the master's is at the top
right. The tick holds the last peak, the number shows the loudest since you
pressed play, and the red light means the track hit full scale. Starting
playback clears them. See [The main screen](getting-started.md#the-main-screen).

**Metronome** — `Space` then small `m` toggles the click while playing. The practice
room's click is its own (see Fingers).

**MIDI clock (drum machines in time)** — `Space+g`, `Tab` to the MIDI
tab, `j`/`k` to a port, `Enter` for off / while playing / always, `h`/`l`
its offset. Full section: [MIDI clock](live-performance.md#midi-clock--drum-machines-in-time).

**MIDI clock in (follow a drum machine or another DAW)** — `Space+g`, `Tab`
to the MIDI tab, `f` steps the sync: internal, then each MIDI input; `F`
straight back to internal; `[` `]` the sync delay by half a millisecond,
`{` `}` by 5 ms. The tempo reads `ext:121.4` while it follows. `R` while the
master is stopped arms recording for its start; play joins it on the next
bar. Full section:
[Following a clock](live-performance.md#following-a-clock--play-in-time-with-your-gear).

**MIDI learn (your own controller)** — Point at a control (an instrument
panel row, a plugin effect's panel row, a track's `vol` / `pan` / `snd`,
the transport's `rec` / `loop` / `met`), press `M`, move a knob or press a
pad. `Space` then small `c` lists what is learned; play, stop and next track are taught
from there. See
[MIDI learn](setup.md#teaching-it-your-knobs-and-pads--midi-learn-m).

**Mix two loops (DJ style)** — In the playground (`Space+x`): launch one
circle, then another — the second waits on deck B. `m` crossfades A into B
over 8 bars (`[`/`]` change it), or `j` down to the mixer and `h`/`l` the
crossfader yourself. See Playground.

**Mixer (every strip side by side, the EQ knobs)** — `Space+4` from
anywhere. `h`/`l` pick a strip, `j`/`k` a control (EQ in, low cut, HIGH,
MID and its frequency, LOW, the sends, pan, mute, solo, arm, the fader);
`Enter` holds it and `k`/`l` turn it up, `h`/`j` down (capitals for big
steps), or flips a switch; `Backspace` resets it; `m`/`s`/`r` mute, solo,
arm; `e` EQ in/out; `y`/`p` copy an EQ to another strip; `Esc` lets go,
then goes back. See The mixer.

**Modulation (Wavetable)** — Select the Wavetable's track, `Space+3`, `Tab`
until `[inst]`, `v` for the panel, walk to a knob, `a`: `j`/`k` a source,
`Enter`, `h`/`l` how far it moves the knob, `Enter` keeps it. `A` on the
knob lists what moves it. See [The Wavetable](instruments.md#the-wavetable).

**Mono check (hear the mix in mono)** — `Enter` on the master row's `mono`
cell. `-- MONO --` shows while it is on; exports stay stereo.

**Motion (sparks and glow)** — On full to start; `Space+*` steps it off → calm → full.
In the window version it is a setting of its own, and a Mac set to Reduce
Motion opens the window with it off. See
[Motion](automation.md#motion--the-screen-moves-with-the-music-space).

**Mouse** — Always on alongside the keys. Click a track, a clip, a tab, a
transport switch, a knob, a list row or a hint on the bottom bar: it does
what the key for it does, and the keys carry on from there. A click outside
a mode leaves it as `Esc` would.
Double-click is `Enter` — except on a track's level, pan or send, where it
puts the control back to its default, as in the mixer. The wheel scrolls
(and turns a knob you have picked); over the bar numbers it zooms the
lanes. Anything that looks draggable drags: notes, steps, clips, the loop
brace, knobs, an EQ band's dot, a filter's corner, envelope points,
drawbars, fades, a clip's gain tag, automation lines, marks on the ruler.
A note drags by its middle to move it, by its end or its first cell to
resize it; right-click deletes a note. Every drag is one `u`. `Space` then
capital `M` turns the mouse off or on; `Shift` while dragging selects
text. See
[Using the mouse](getting-started.md#using-the-mouse--click-what-youd-press).

**Move circles (the playground's canvas)** — In the playground
(`Space+x`): drag a circle by its name and it lands where you let go. Or
`v` on it, `h`/`j`/`k`/`l` to move it (`H`/`J`/`K`/`L` four at a time),
`Enter` to put it down, `Esc` to put it back. See
[The playground](live-performance.md#the-playground--launch-loops-mix-two-decks-spacex).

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

**Open / save** — `Space+s` opens a **list** of your projects folder with a
name line under it: type a name like `myjam`, `Enter`, and phosphor adds
`.phos` and writes it into the folder on the screen. `Ctrl+S` then saves that
same file instantly, with no list and no question. `Space+o` opens the same
list to read from — `j`/`k` to your project, `Enter` opens it; type letters
to narrow a long list, `h` walks up a folder, `Esc` closes. `/` inside either
list swaps it for a typed path, for a file kept somewhere else. It is one
folder for both, wherever you started phosphor from. See
[Where files live](saving-and-undo.md#where-files-live).

**Organ drawbars (B3)** — Select the organ's track, `Space+3`, `Tab` until
`[inst]`, `]` to a drawbar page (`-- DRAWBARS --`). `h`/`l` picks a bar,
`j` pulls it out and `k` pushes it in (`J`/`K` all the way), digits `0`-`8`
set bars left to right (`888000000`), `Enter` types the whole set, `y`/`p`
copy a set onto another, `t` switches the Leslie fast and slow, `T` stops
it. See [The B3 organ](instruments.md#the-b3-organ).

**Panic** — `Space+!` from anywhere: all sound stops immediately.

**Pattern (type a rhythm, Strudel style)** — Select a drum or instrument
track, then `"` (or `Space` then `"` from anywhere): type `bd*2 [~ sn] hh*4`
or `c3 e3 <g3 b3>`, `Enter` plays it as a looping clip — while the song
plays, from the next bar. `"` on a pattern clip changes it; `c` in its piano
roll prints it to notes. Errors show under the field with their column.
Full page: [Pattern lanes](pattern-lanes.md).

**Phrases** — A take kept as notes instead of audio, replayed through one
instrument. Open the pad map, press `i` and pick an instrument, then `p`
until the banner reads `take: phrase`. `r` arms, play, `r` again: the notes
land as a `phr` row in the sound list, four to a pad, one `u` deep. The
sampler has **one** child instrument for all of them — landing a phrase
points it at what you just played, and a phrase from a different instrument
replaces it for every phrase on the kit, which the flash says out loud. A
phrase's controls are `vel`, `mute` and `keytrk` and nothing else; `[`/`]`,
`1`–`8`, `m` and `d` reach its row the same as any other. See
[Phrases](sampler-and-drums.md#phrases--the-performance-instead-of-the-audio).

**Pitch-edit a recorded vocal (move its notes)** — Select the audio track,
`Space+3`, `Tab` to `[piano roll]`, `Enter`: `-- PITCH --`. `h`/`l` picks
a note (`H`/`L` a run), `j`/`k` moves it a semitone (`,`/`.` 5 cents), `Q`
corrects every note toward the chords by an amount, `~` flattens a
vibrato, `t` cuts a note, `g` joins, `Backspace` puts it back, `Esc`
leaves. The take itself never changes; `u` undoes. Full section:
[Pitch editing](mixing-and-effects.md#pitch-editing--fix-a-recorded-vocal-note-by-note).

**Pitch a track up or down** — Select the track, `h`/`l` to its `fx` cell,
`Enter`, `j`/`k` to *pitch shifter 1*, `Enter`. `Enter` on its slot opens
the panel; `j`/`k` to `semi`, `h`/`l` a semitone at a time. Full section:
[Pitch Shifter 1](mixing-and-effects.md#pitch-shifter-1--move-a-track-or-the-whole-mix-up-or-down).

**Play / stop** — `Space` twice toggles play, from anywhere the menu opens
(the same as `Space+p`); `Space+0` stops and returns the
playhead to bar 1.

**Play the computer keyboard** — `Ctrl+K` from anywhere: the letters play
the selected instrument track, `a` is middle C. `z`/`x` octave, `c`/`v`
velocity, `Backspace` undoes, `Esc` leaves. See
[Play your computer keyboard](setup.md#play-your-computer-keyboard--ctrlk).

**Playground (launch loops, mix A to B)** — `Space+x` from anywhere, or
click `playground` at the top left. `a` adds a circle (a wav, an mp3 or a
song clip), `Enter` or a click launches it, `m` mixes deck A into deck B,
`e` plays a circle in your headphones, `x` stops, `Esc` goes back to the
song while the decks play on. Full section:
[The playground](live-performance.md#the-playground--launch-loops-mix-two-decks-spacex).

**Plugins (CLAP, VST3)** — An instrument: `Space` then small `a`, the **Plugins**
family, `Enter`. An effect: select the track, `h`/`l` to its `fx`
cell, `Enter`, `j`/`k` to the last row, **plugins**, `Enter`. Type to narrow
the list, `Enter` picks; **rescan** at the bottom looks again. Its panel is the
same keys as any instrument's or effect's. See
[Plugins](instruments.md#plugins--clap-and-vst3).

**Presets** — Select an instrument track, `Space` then small `w` (or `w` on its
panel): its preset browser opens. `j`/`k` rows, `Enter` on a preset loads it,
`Enter` on the save row names and saves the current panel, `/` finds, `n`
renames, `*` stars, `d` deletes (confirmed), `Esc` closes. `W` on the panel
saves without the window. See
[Presets and favourites](sounds.md#presets-and-favourites--your-sounds-in-every-song-w--spacef).
For the stars, see Favourites.

**Effect presets** — `w` on a built-in effect (its panel, its face, or its row
in the rack): your presets of it, then its factory ones (`big hall`,
`slapback`, `low cut`…). `Enter` loads one (one undo step), the top row saves,
`W` saves without the window, `*` stars. In the effects browser, `w` on an
effect opens its presets under it (`w` again folds them) and `Enter` adds
the effect with one. See
[Effect presets](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w).

**Programs and banks (factory sounds)** — Select an instrument track,
`Space+3`, `Tab` to `[inst]`, `k` up to the program. `h`/`l` step the
programs of this bank and come round inside it; `H`/`L` step the bank and
keep the program number. On the Junos, Jupiter-8, Phosphor Synth and CS-80
the bank shows over the patch: `k` once more is the bank, where `h`/`l`
change it. Right-click either for a menu. See
[Programs and banks](controls.md#programs-and-banks).

**Progressions** — Open the chord device's panel (see Chord device), press
`e`: the progression editor opens. `j`/`k` picks a chord row, `Tab` the
column (root / quality / bass), `h`/`l` turns it. `a` adds a chord, `d`
removes one, `r` arms learn — play any chord on your controller, lift, and
that exact voicing lands in the row. `[`/`]` browse your saved library,
`n` names the progression, `s` saves it, `Enter` loads it into the device,
`Esc` closes.

**Quantize** — Open the piano roll on the clip, highlight the notes (or
none, for the whole clip) and press `Q`; or `Space+q` for the card: `j`/`k`
between grid, swing, strength (0–100%) and ends, `h`/`l` adjusts (`H`/`L`
by more), `Enter` keeps it from any row, `Esc` puts the notes back. To
quantize *as you record*, set record quantize in the `[settings]` tab. See
[Note tools](editing.md#note-tools--quantize-swing-groove-legato-strum-q--).

**Quit** — `q` in the tracks or transport pane, or `Ctrl+C` where there is
nothing to copy: it asks `Quit Phosphor?  y/n`. With changes since the song
was saved or opened both ask `Unsaved changes — quit anyway?  y/n` instead;
a second `Ctrl+C` at either question is yes.

**Razor (cut clips with the mouse or the keys)** — On the tracks pane press
`t`, or click the `✂` left of the bar numbers: `-- RAZOR --`. Click a clip
to cut it where the line under the pointer is; or `h`/`l` walk the red cut
line a grid step (`H`/`L` a bar, `j`/`k` another track) and `Enter` cuts.
`Esc`, `t` or the `✂` again ends it. Full section:
[Cutting clips](editing.md#cutting-clips--the-razor-s-t).

**Record** — Arm a track (see Arm), press `Space` then small `r` to arm the transport,
then `Space+p` to roll — with a count-in first if you set one. `R` on a
selected track starts loop-recording; `R` while already playing punches in
right there, no rewind. `Space+1` → the `take` element chooses overdub
(each pass layers) or re-record (the loop range clears first). While
recording, `u` scraps the pass under your fingers and the loop keeps
rolling.

**Record one bar only (the punch)** — Put the loop brace on the bars to
fix (`Space` then small `l`), then `Space` `|` (or `Enter` on the transport's `punch`
cell) turns the punch on with a bar of pre-roll. `R` starts the song a bar
early and records only inside the brace. See
[Comping and punching in](recording.md#comping-and-punching-in--the-best-of-every-take-e-space-).

**Record the set (the playground)** — `b` in the playground records what
the room hears to a wav in the export folder; `b` again stops and keeps it.

**Redo** — `Ctrl+R`, everywhere (`Ctrl+Y` too).

**Rename a track** — Select the track, `h`/`l` to its label cell, press
`n`, type the name (8 characters max), `Enter`.

**Resample (record an instrument onto a pad)** — Open the pad map, stand on
the pad you want, press `i`, `j`/`k` to an instrument, `Enter`. The track now
plays that instrument instead of the sampler, through its own effects and
fader, and your keys are a performance. `r` arms, you play, `r` lands the
take on the pad — named, selected, one `u` away. Stopped, the take starts on
your first note and rings out to silence; rolling (`Space+p`), it is cut to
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

**Returns (add, name, delete)** — On a return's row (lettered **A**, **B**
… under your tracks) or the master's: `a` adds a return with its effect
menu open, `n` names it, `d` deletes it (asking; `u` brings it back with
its sends). Eight at most. `Space` then small `a` → **Tracks** → **Return track** adds
one from anywhere.

**Ribbon (CS-80)** — On the CS-80's face (`[inst]`, a face at least 16 rows
tall, as on a 40-row screen), drag along the ribbon above the keys: it bends
from where you press and springs back when you let go. Hold a key there and
drag up to press it harder. A pitch wheel does the ribbon's bend when `bend`
is `RIBBON`; in a small terminal, where the face has no room for the strip,
the pitch wheel is the ribbon, and key pressure comes from a MIDI keyboard
that sends it.

**Right-click menu** — Right-click a clip, a selection, an empty stretch of
lane, a track's name, the bar numbers, the loop brace, an automation lane,
an effect slot, an EQ band or an instrument's control (on a Mac, `Ctrl`+click
too): a menu of what you can do there, each item with its key. From the
keys, `?` on the tracks pane opens it for whatever the cursor is on
(`Space` `?` from anywhere). If iTerm2 keeps right-clicks for its own menu,
Phosphor notices and, on your first click, says where the setting is:
*Settings › Pointer › "Right click reported to apps"*. It works as soon as
you tick it; `?` works either way. See
[Right-click menu](editing.md#right-click-menu--what-you-can-do-here-).

**Sample from your browser (record the computer)** — On an audio track's
header, `Enter` on the input cell until it reads `sys`; on a Mac `o` there
picks one app. `R` records what the computer plays, `R` stops, and `C` on
the clip chops it onto a new sampler track. Full section:
[Sample from your browser](recording.md#sample-from-your-browser--record-what-the-computer-plays).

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
Zones). Full section: [Sampler](sampler-and-drums.md#sampler--a-sound-on-every-key).

**Scale snap** — Set the song's key (see Key), then a track's follow cell
to **scale**: its notes land in the key.

**Scope (vectorscope and spectrum)** — `Space+=` from anywhere: the mix
as it leaves, in the clip view's place, with CORR, WIDTH and BAL on its top
line. `Space+=` again closes it. See
[Motion](automation.md#motion--the-screen-moves-with-the-music-space).

**Search (every action and key)** — `Space` then `/`, and type: the menu
lists the actions and the keys from help that match. `Enter` runs an action
or opens the help card for a key.

**Sections (song parts)** — `Space+t`, `k` to the sections row, `a` on a bar
names a section there. `J`/`K` move it with its music, `v` holds its start
for `h`/`l` to move (the music stays), `Enter` loops it, `y`/`p` copy and
stamp it, `n` renames, `d` deletes. A section copied or moved travels
whole, its ringing notes with it; to copy part of one, brace it and use the
loop's `y`/`p`/`D` (see Loop), which cuts notes at the brace's end. See
[Arranging](arranging.md#arranging--sections-groups-freeze).

**Send to a reverb or delay** — Select the track, `h`/`l` to its send
cells (the third line: pan, send **A**, send **B**), `Enter`, then `h`/`l`
1% or `H`/`L` 10% — or type the amount, `35` for 35%. Drag a send to
turn it; double-click it to put it off, as a double-click puts the level
and the pan back.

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

**Several clips** — On a clip, `H`/`L` widens the selection to the next
clip and `J`/`K` to the clip on the track below or above; `Ctrl`+click
(on a Mac `Shift`+ or `Option`+click) adds one; a drag on an empty stretch of lane draws a box. `y`, `d`, `Space d`
and a drag then act on all of them. `Esc` clears.

**Sidechain (duck the bass with the kick)** — Put a compressor on the
track (see Add an effect), `j` down its panel to **source** and press
`Enter` (or click it): pick a track, or one pad of a drum kit or sampler —
**Drums · kick**. `h`/`l` steps the same list. **listen** plays the source
alone. See [Sidechain](mixing-and-effects.md#sidechain--another-sound-ducks-this-one).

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
`Master.wav`. Full section: [Stems](import-export.md#stems--every-track-as-its-own-file).

**Swing** — See Groove: `;` in the piano roll swings the clip as it plays,
the notes left where they are. The quantize card's swing moves the notes
(see Quantize).

**Tempo** — `+`/`-` from anywhere. Or `Space+1`, `Enter` on the BPM
element, `h`/`l` to walk it, `Esc` to release. With tempo changes in the
song, `+`/`-` move the one under the playhead.

**Tempo changes and ramps** — `Space+t` opens the ruler. `h`/`l` to the
bar, `a`, type the tempo, `Enter`. At bar 1 that's the whole song's tempo;
at a later bar it changes from there and the bars before stay. `r` makes
the tempo ramp to the next change. Full section: [the ruler](arranging.md#tempo-changes-and-time-signatures--the-ruler).

**Theme** — `Space+v` cycles the color theme.

**Time signature** — `Space+t` opens the ruler, `j` to the time sig row,
`h`/`l` to the bar, `a`, type `7/8` (or `3/4`, `3 4`, `6/8`…), `Enter`. At
bar 1 it's the whole song's; at a later bar it starts there. The bars
after it redraw and renumber, and the metronome follows.

**Time-stretch (loops follow the tempo)** — Load a loop onto a sampler pad
(`a`): it learns its tempo and follows the song's. Open the pad map, `j`/`k`
to the sound's `sync` (off · beats · smooth · repitch) or `bpm`, `Enter` to
hold it, `h`/`l` to change it — on `bpm`, `H`/`L` halve or double, a digit
types it. On a locked audio clip: `w` sync, `<`/`>` its tempo, `{`/`}`
half/double. Full section:
[Time-stretch](arranging.md#time-stretch--loops-follow-the-tempo).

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
[Tonnetz](chords-and-scales.md#tonnetz--walk-from-chord-to-chord-one-key-a-move).

**Tour (the first keys, again)** — `Space` then `h`, `Enter` on **tour**,
the first topic: six cards. `Enter` or `l` next, `h` back, `Esc` ends it
and goes back to help. See
[The tour](getting-started.md#the-tour--the-first-keys-in-six-cards).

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
newest-first. `Space+z` lists every step to go back to any of them.

**Velocity** — Notes draw brighter the harder they were hit, so dynamics
are visible at a glance. In the piano roll, `,`/`.` make the note under
the cursor (or the highlighted notes) softer or louder, `<`/`>` in bigger
steps. Press `A` for the velocity lane under the notes: a stem per note,
as tall as it is loud. `k`/`j` move the column's notes (or the highlight)
up and down, `r` ramps the highlight, `d` puts them back to the default.
Click a column of the lane to set it, or drag across to draw a line.
Edit mode's `,`/`.` work too. The velocity new notes get is in the
`[settings]` tab. For how *often* a note plays rather than how hard, see
Chance. Full section: [Velocity lane](editing.md#velocity-lane--how-hard-each-note-plays).

**Versions** — `Space+u`: copies of the song kept on their own — every
5 minutes of changes, each save's old file, before a plugin loads, and
whatever "quit anyway" let go. `Enter` on one goes back to it, keeping now
as well. Full section: [Saved versions](saving-and-undo.md#saved-versions--spaceu).

**Vintage sampler (the 12-bit sound)** — Select the track, `h`/`l` to its
`fx` cell, `Enter`, `j`/`k` to *vintage sampler 1*, `Enter`. `Enter` on
its slot opens the knobs: `bw` down for grit, `input` up for crunch. Full
section: [Vintage Sampler 1](mixing-and-effects.md#vintage-sampler-1--the-12-bit-sampler-sound).

**Volume (the fader)** — Select the track, `h`/`l` to its fader, `Enter`
to hold it: `h`/`l` move it 1 dB, `H`/`L` 6 dB (a big move stops at 0 dB on
the way past), `Esc` lets go. The send buses and the master have one too:
a bus's sets its return level, the master's the whole song's.

**Wavetables of your own** — Select the Wavetable's track, `Space+3`, `Tab`
until `[inst]`, `v` for the panel, `]` to an oscillator's page. `i` imports
a table file (`.wav`, `.wt`, `.mp3`), `w` writes the table to your library,
`e` edits it wave by wave: `Enter` holds a wave to draw on, `a`/`d` add and
delete waves, `f` fills between them. See [The Wavetable](instruments.md#the-wavetable).

**Wingman (see the chords' keys while you play)** — Select the track you
play, open `[trk fx]`, `a`, pick `wingman · midi`. The roll's keys light
the notes another track is sounding, and the roll's top row names its
chord and the next one. `Enter` on it, `h`/`l` picks the track to follow.
See [Wingman](live-performance.md#wingman-see-another-tracks-keys-while-you-play).

**Window version (optional)** — Only in `phosphor --gui`, never in the
terminal: text size with Cmd `=` / `-` / `0` on a Mac, Ctrl+Shift `=` / `-`
/ `0` elsewhere; the glow with Cmd+G (Ctrl+Shift+G elsewhere: full, soft,
off); paste text with Cmd+Shift+V, or Ctrl+Shift+V / Shift+Insert;
F11 fills the screen on Windows and Linux (on a Mac, the window's green
button). Cmd+Q or Cmd+W closes it on a Mac, asking about unsaved changes
as quitting always does. `Space+*` sets the window's motion on its own,
apart from the terminal's. Every other key is the same as in the terminal.
See [Window version](setup.md#window-version-optional).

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
[Sampler](sampler-and-drums.md#sampler--a-sound-on-every-key).

**Zoom** — The lanes: `z` closer, `Z` further out (in the tracks pane), or
the wheel over the bar numbers, about the bar under the pointer.
The piano roll: `z` / `Z` the same way, `w` the whole clip or the
highlight and back, `Ctrl`+wheel or `Alt`+wheel, or the wheel over the
strip at the top.
See [Long clips](editing.md#long-clips-in-the-piano-roll--zoom-the-strip-go-to-a-bar-z-w-g).

---

See also: [Controls, screen by screen](controls.md) · [Getting started](getting-started.md) · [Setting up](setup.md)
