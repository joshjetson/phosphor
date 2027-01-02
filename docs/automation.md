# Automation and movement

[Phosphor](../README.md) › Automation and movement · [All the docs](../README.md#all-the-docs)

How to make knobs move on their own: an LFO that wobbles a knob, lanes you
draw or record over the song, the device faces that show what a sound is
doing, and the motion on screen while the song plays.

**On this page**

- [LFO — a knob that moves by itself (~)](#lfo--a-knob-that-moves-by-itself-)
- [Automation lanes — knobs moving over the song (A)](#automation-lanes--knobs-moving-over-the-song-a)
  - [Recording knob moves (Space then capital A)](#recording-knob-moves-space-then-capital-a)
- [Device faces — see the sound, eight knobs at a time (v)](#device-faces--see-the-sound-eight-knobs-at-a-time-v)
- [Motion — the screen moves with the music (Space+*)](#motion--the-screen-moves-with-the-music-space)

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
| `0` | straighten that segment again |
| `\|` | make that segment a step |
| `d` / `D` | delete the point / clear the lane (asks) — with the loop brace on, `d` off a point asks to delete the points in the brace |
| `y` / `p` | copy the point (or the brace's points), paste at the cursor |
| `[` / `]` | the track's other lanes |
| `c` | pick the control the lane draws (`/` finds one by name) |
| `Backspace` | play an overridden lane again |

With the mouse: click the lane to add a point on the line, drag a point to
move it (a row up or down is a small step, so the lane's height never
limits you), drag from an empty spot to draw a straight ramp, and drag up
or down starting on the line between two points to bend that segment.
Right-click a point to delete it; right-click empty ground, or the lane's
name, for the lane's menu: add a point here, bend, hold to the next point,
copy and paste points, pick the control, the lane before or after, play it
again, clear the lane. Each gesture and each ride of the keys is one `u`.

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

On an oscillator's page (OSC, DCO or VCO) the big picture is the wave it
makes, two cycles of it, played by the oscillator itself: turn the shape,
the pulse width or the sub and the wave changes with it. `WAVE` above it
names what you are hearing (`saw+pulse 30%`, `tri→saw · sync`); a synced
oscillator is drawn against the one that restarts it, and one whose level
is down says `not heard` and draws dim. The filter's curve sits beside it.

`v` swaps the face for the **panel**: every control at once, grouped as the
front panel groups them, with the pictures above — the one your cursor is
changing lit. Phosphor remembers which you like for each kind of device.

- **Faces:** Phosphor Synth, Juno-60, Juno-106, Jupiter-8, Odyssey, Little Phatty,
  Prophet-6, TEO-5, DX7 (its algorithm and its operators' envelopes), the
  B3 organ (its drawbars, a set a page — see [The B3 organ](instruments.md#the-b3-organ)), the
  CS-80 (see [The CS-80](instruments.md#the-cs-80)), the Wavetable (see
  [The Wavetable](instruments.md#the-wavetable)), EQ,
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
- **On an effect**, `w` opens its presets and `i` steps the live signal
  meters — see [Effect presets](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w)
  and [See the sound go through an effect](mixing-and-effects.md#see-the-sound-go-through-an-effect-i).
- **The Deck**'s eight column knobs turn the page the face shows.
- Every turn undoes with `u`. On a small screen the picture steps aside
  and the knobs fold into words.

**With the mouse**, drag a knob up or right to turn it up, and the reading
under it drags the same way. The pictures drag too, each doing what a key
already does:

- **A filter's corner** (every synth with a filter, and the filter effect):
  across for the cutoff, up for the resonance.
- **An envelope's corners:** the top of the attack across for the attack,
  the decay corner across for the decay and up for the sustain, the end
  across for the release.
- **An EQ band's dot:** across for its frequency, up for its gain; the
  wheel turns its Q once it is picked; a double-click switches it on or off.
- **The organ's drawbars**, the compressor's knee (across the threshold, up
  a gentler ratio), the gate's threshold, the delay's first repeat (across
  its time, up its feedback), the time processor's A and B, the pitch
  shifter's ▼, the saturator's curve, the utility's width bar and the
  wavetable's playing frame.

A drag is one `u`, and on a frozen track it asks first, as the keys do.
The wheel turns a control only once a click has picked it; elsewhere it
scrolls. Right-click a knob for its menu (type a value, learn a controller,
an LFO, presets, face or panel). See
[Using the mouse](getting-started.md#using-the-mouse--click-what-youd-press).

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
- **The envelope's dot.** On a synth's envelope picture, a dot rides the
  newest note's envelope while the song plays — and while you play keys
  live — whenever motion is on.

Motion starts on **full**: plenty of sparks, and a flash on the lanes as
each note starts. `Space` then `*` steps the setting: **off** (the screen
as it always was, nothing flashing — the light choice over SSH, on a
Raspberry Pi, or if flashing bothers you), **calm** (glow and a few
sparks) and back to **full**. What you pick is kept for the next time you
start Phosphor. If you had motion on calm before, it moves to full once
when you update; `Space` then `*` puts calm back.

The optional window (`phosphor --gui`) keeps its own motion setting,
drawn as soft light, with a glow you step with `Cmd+G` — see
[Window version](setup.md#window-version-optional).

**The scope.** `Space` then `=` puts the scope where the clip view was:
the mix as it leaves for your speakers. On the left, a vectorscope — a
mono sound stands straight up, a wide one spreads sideways. On the right,
the spectrum from 30 Hz to 16 kHz as a stack of lines, the newest in
front. The top line reads `CORR` (red below zero: that part disappears on
a mono speaker), `WIDTH` and `BAL`. `Esc` closes it, and so do `Space`
`=` again and going to the clip view.

---

See also: [Mixing and effects](mixing-and-effects.md) · [Arranging](arranging.md) · [Setup](setup.md)
