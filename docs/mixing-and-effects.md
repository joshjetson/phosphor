# Mixing and effects

[Phosphor](../README.md) › Mixing and effects · [All the docs](../README.md#all-the-docs)

How to balance a song: sends, returns and the master, the mixer with every
strip side by side, sidechain ducking, and each of Phosphor's own effects,
one section apiece.

**On this page**

- [Effects at a glance](#effects-at-a-glance)
- [Adding an effect — the effects browser](#adding-an-effect--the-effects-browser)
- [Effect presets — keep a setting, use it in any song (w)](#effect-presets--keep-a-setting-use-it-in-any-song-w)
- [See the sound go through an effect (i)](#see-the-sound-go-through-an-effect-i)
- [Sends, returns and the master](#sends-returns-and-the-master)
- [The mixer — every strip side by side (Space+4)](#the-mixer--every-strip-side-by-side-space4)
- [Compressor — even out the loud and the soft](#compressor--even-out-the-loud-and-the-soft)
- [Sidechain — another sound ducks this one](#sidechain--another-sound-ducks-this-one)
- [EQ — eight bands to shape the tone](#eq--eight-bands-to-shape-the-tone)
- [Delay — echoes in time with the song](#delay--echoes-in-time-with-the-song)
- [Reverb — put it in a room](#reverb--put-it-in-a-room)
- [Tape — wow, flutter and a soft top end](#tape--wow-flutter-and-a-soft-top-end)
- [Vintage Sampler 1 — the 12-bit sampler sound](#vintage-sampler-1--the-12-bit-sampler-sound)
- [Time Processor 1 — chorus, flanger, doubler](#time-processor-1--chorus-flanger-doubler)
- [Pitch Shifter 1 — move a track or the whole mix up or down](#pitch-shifter-1--move-a-track-or-the-whole-mix-up-or-down)
- [Limiter — make a track or the whole song loud without going over](#limiter--make-a-track-or-the-whole-song-loud-without-going-over)
- [Vocoder — plug in a mic and make the synth talk](#vocoder--plug-in-a-mic-and-make-the-synth-talk)
- [Filter — sweep it, wobble it, let the kick open it](#filter--sweep-it-wobble-it-let-the-kick-open-it)
- [Saturator — warmth, grit and fuzz at the same loudness](#saturator--warmth-grit-and-fuzz-at-the-same-loudness)
- [Gate — cut the spill and the hum, or key a snare off the kick](#gate--cut-the-spill-and-the-hum-or-key-a-snare-off-the-kick)
- [Utility — gain, width, mono bass and phase](#utility--gain-width-mono-bass-and-phase)
- [Tune — auto-tune that follows your song](#tune--auto-tune-that-follows-your-song)
- [Pitch editing — fix a recorded vocal note by note](#pitch-editing--fix-a-recorded-vocal-note-by-note)

---

## Effects at a glance

Phosphor has fifteen effects of its own, five MIDI effects that change the
notes before the instrument plays them, and one job that runs once on a
clip. Your own CLAP and VST3 effects go beside them. Every one of them is
in the [effects browser](#adding-an-effect--the-effects-browser), in the
same sections as here.

| Section | Effect | What it does |
|---|---|---|
| EQ & filter | [EQ](#eq--eight-bands-to-shape-the-tone) | Eight bands: cut the mud, add air, a low cut |
| | [Filter](#filter--sweep-it-wobble-it-let-the-kick-open-it) | Sweep the lows or the highs away, wobble it in time |
| Dynamics | [Compressor](#compressor--even-out-the-loud-and-the-soft) | Evens out the loud and the soft; ducks to the kick with a [sidechain](#sidechain--another-sound-ducks-this-one) |
| | [Gate](#gate--cut-the-spill-and-the-hum-or-key-a-snare-off-the-kick) | Silence between the hits |
| | [Limiter](#limiter--make-a-track-or-the-whole-song-loud-without-going-over) | A ceiling nothing passes; makes the song loud |
| | [Utility](#utility--gain-width-mono-bass-and-phase) | Gain, pan, width, mono bass and phase |
| Drive & colour | [Saturator](#saturator--warmth-grit-and-fuzz-at-the-same-loudness) | Warmth to grit, at the same loudness |
| | [Tape](#tape--wow-flutter-and-a-soft-top-end) | Wow, flutter and a soft top end |
| | [Vintage sampler](#vintage-sampler-1--the-12-bit-sampler-sound) | The 12-bit sampler sound |
| Space & time | [Delay](#delay--echoes-in-time-with-the-song) | Echoes in time with the song: digital, bucket-brigade or tape; a new song has one on return B |
| | [Reverb](#reverb--put-it-in-a-room) | Puts it in a room; a new song has one on return A |
| | [Time processor](#time-processor-1--chorus-flanger-doubler) | Chorus, flanger, doubler |
| Pitch & voice | [Pitch shifter](#pitch-shifter-1--move-a-track-or-the-whole-mix-up-or-down) | Moves the pitch and keeps the time |
| | [Vocoder](#vocoder--plug-in-a-mic-and-make-the-synth-talk) | Makes a synth talk |
| | [Tune](#tune--auto-tune-that-follows-your-song) | Auto-tune that follows your song, or the notes you play |
| MIDI effects | [Chord](chords-and-scales.md#chord-device--one-key-plays-a-whole-chord) | One key plays a whole chord |
| | [Chordulator](chords-and-scales.md#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss) | Fits what you play to the chords |
| | [Tonnetz](chords-and-scales.md#tonnetz--walk-from-chord-to-chord-one-key-a-move) | Walks from chord to chord on a grid |
| | [Arp](chords-and-scales.md#arpeggiator--play-held-notes-one-by-one) | Plays held notes one by one |
| | [Wingman](live-performance.md#wingman-see-another-tracks-keys-while-you-play) | Shows another track's keys while you play |
| Audio processing | [Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads) | Cuts a recording onto a sampler's keys or pads |
| Plugins | [CLAP and VST3](instruments.md#plugins--clap-and-vst3) | The effect plugins on your computer |

Three things work the same on every built-in effect:

- **Presets.** `w` opens the effect's presets, `W` saves one, `*` stars
  it — see [Effect presets](#effect-presets--keep-a-setting-use-it-in-any-song-w).
- **Live signal.** While the song plays, in and out meters show what the
  effect does, and the EQ and filter draw the spectrum behind their curve.
  `i` steps it — see [See the sound go through an effect](#see-the-sound-go-through-an-effect-i).
- **Faces.** The EQ, compressor, reverb and delay open on a big picture
  with eight knobs; `v` swaps to the full panel — see
  [Device faces](automation.md#device-faces--see-the-sound-eight-knobs-at-a-time-v).
  On a track, a knob takes an [LFO](automation.md#lfo--a-knob-that-moves-by-itself-) (`~`)
  or an [automation lane](automation.md#automation-lanes--knobs-moving-over-the-song-a)
  — every effect's but the EQ's, for now.

With the mouse, the pictures drag too: an EQ band's dot, a filter's
corner, the compressor's knee, the gate's threshold, the delay's first
repeat. Right-click a slot or a knob for its menu. See
[Using the mouse](getting-started.md#using-the-mouse--click-what-youd-press).

---

## Adding an effect — the effects browser

Open a track's rack (`Enter` on its `fx` cell) and press `a` — on a track
with no effects yet, `Enter` opens the browser straight away. The effects
browser is built like the add browser (`Space` then `a`):

- **Sections down the left** — Recent, Favourites, EQ & filter, Dynamics,
  Drive & colour, Space & time, Pitch & voice, MIDI effects, Audio
  processing and Plugins. `h`/`l` move between the sections and the list,
  `j`/`k` move down a column.
- **`Enter` adds** the effect under the cursor at its place in the chain —
  the card on the right says where (`slot 3 on bass, after comp`). One `u`
  takes it out again.
- **`/` searches** names, what they do and the sections: `room` finds the
  reverb. `*` stars a favourite, and `1`–`4` add one of the last four you
  added.
- **Nothing is hidden.** A row the track cannot take is dimmed and says
  why instead — `midi effects need an instrument track` on the master.
- **Plugins** — `l` on the Plugins section opens your effect plugins; type
  to narrow the list, `Enter` loads one, `Esc` comes back.
- **Audio processing** holds jobs that run once on a clip rather than
  sitting on the track. The first is **auto chop**, which cuts a recording
  onto a sampler's keys, with a clip that plays it back — see
  [Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads).

It opens where you left it. On a small terminal the card folds into two
lines at the bottom.

---

## Effect presets — keep a setting, use it in any song (`w`)

Dialled in a reverb you love? Keep it. On any built-in effect — its panel,
its face, or its row in the rack — press `w`. The preset window opens:

- **The top row saves** the effect as it is now, under a name you type.
  `W` does the same without the window: over the preset the effect was
  loaded from (it asks first), or under a new name.
- **Your presets**, A to Z, come next. `Enter` loads one onto the effect —
  every control at once, one `u` to go back. `n` renames, `d` deletes (it
  asks), `/` finds one as you type.
- **The factory presets** sit below yours, marked `factory`. You can't change
  or delete them; load one and save your own copy instead. A few to start
  from: reverb `small room`, `big hall`, `plate`, `vocal plate`, `ambient
  wash`, `spring`; delay `slapback`, `dotted eighth`, `ping-pong`, `quarter
  echo`, `dub`; EQ `low cut`, `vocal presence`, `air`, `de-mud`,
  `telephone`; tape `cassette`, `reel to reel`, `worn tape`, `tape glue`;
  the vintage sampler's `12-bit classic`, `crunchy drums`, `dusty`; utility
  `mono bass`, `wide`, `-6 dB`. The compressor's characters and the other
  effects' sounds are their factory presets too.
- **`*` stars a preset.** On the effect it stars the one it was loaded from.
  Starred presets show in your favourites (`Space` then capital `F`), under
  the effect's name, and every preset — yours and the factory ones — is in
  the library (`Space` then capital `L`): type `big hall` and `Enter` puts it
  on the reverb you have open, or adds a new reverb — the bar says which
  slot it landed on.
- **Straight from the effects browser:** `w` on an effect opens its presets
  under it, and `w` again folds them. `Enter` on `big hall` adds a reverb already set
  to it — one step, one `u`.

The tile for the effect, along the top of its page, names the preset it was
loaded from. Your presets are kept on this computer, one file per effect in
`<app dir>/presets/` (`fx-reverb.json` and so on), the same for every song.

Good to know:

- **Returns stay all wet.** Loading a reverb or delay preset onto a return
  keeps its mix at 100%, and a preset you saved on a return keeps the mix of
  the effect it lands on — so it never drowns a track in its own echo.
- **Not part of a preset:** the bypass switch and the sidechain key stay
  with the slot. A lane or LFO on a knob keeps playing over the preset.
- **Copying a whole effect** to another strip is still `y` and `p` in the
  rack — settings and all.
- **Plugins** keep their own presets in their own window, so `w` on a plugin
  effect says so.

---

## See the sound go through an effect (`i`)

Open any of Phosphor's own effects and play the song: the panel shows the
sound going through it as it plays — on a track, a return, the master, a
playground circle or a Dream Synth layer alike.

- **Every effect** has two meters along the bottom: **in**, what reaches
  the effect, and **out**, what it passes on. A compressor's out sits under
  its in by what it takes off; a reverb's shows its tail.
- **The EQ and the filter** show the sound's spectrum behind their curve,
  from 20 Hz to 20 kHz: what comes out in green, what goes in dimmer
  behind it. Boost a band and the green rises over the dim one there; cut
  one and the dim one shows above it. On a short screen, where the curve
  has no room, the spectrum is shown on its own.
- **The saturator** rides a dot on its curve where the sound's peaks are:
  a dot in the bend is a sound being driven.
- The compressor, limiter and gate keep their own reduction meters and
  history beside these.

`i` steps what is shown: in and out, out alone, or off. It is one choice
for every effect, kept for next time. The spectrum leans up 4.5 dB an
octave, as most analysers do, so a normal mix reads level rather than as a
slope falling to the right. When the song stops the picture falls away and
the screen rests. Showing it never changes the sound or an export.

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
while it is held — `35` and `Enter` is 35%, and lets the cell go. Drag
the cell with the mouse to turn it; double-click it to put it off, as a
double-click puts a track's level and pan back. Sends read in percent:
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
a reverb, a delay, a compressor; `Esc` leaves it empty. `Space` then small `a` → Tracks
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

---

## Compressor — even out the loud and the soft

A compressor turns the loud moments down, so a vocal sits steady, a bass
stays even and a drum bus hits as one. Its automatic makeup brings the
level back up, so what changes is the shape of the sound, not how loud it
is.

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **comp** under **Dynamics**, and `Enter`.
2. It opens on its face: the curve, with a dot where your sound is
   hitting it, and the gain it takes off. `v` swaps to the full panel.
3. Start from a character on the top row, then set `thresh` until the
   `gr` meter moves on the loud notes.

| Row | What it does |
|-----|--------------|
| `char` | 9 ready-made characters: *basic* (where it starts), *bus glue*, *mix glue*, *drum smash*, *all buttons*, *vocal level*, *parallel*, *pumping*, *auto ratio*. Each sets every knob |
| `thresh` | Where it starts to work, −60 to 0 dB. Lower is more |
| `ratio` | How hard it turns down past the threshold, from 1:1 (nothing) to ∞:1 (a wall) |
| `knee` | 0 to 24 dB: a soft knee eases in, a hard one bites at once |
| `attack` | How fast it grabs, 0.05 to 100 ms. Slower lets a drum's click through |
| `releas` | How fast it lets go, 5 ms to 3 s. Greyed while `arel` is on |
| `arel` | `off`, `auto` or `auto 2`: a release that follows the music. Turning `releas` puts it back to `off` |
| `makeup` | Level back up, ±30 dB. Greyed while `mkauto` is on; turning it takes it over at the value it had |
| `mkauto` | On: the makeup follows the threshold and ratio, so the level stays put |
| `mix` | Blend with the dry sound: parallel compression at 50% |
| `sense` | `peak` or `rms`: listen to each peak, or to the average level |
| `schpf` | A low cut on what the compressor hears, 20 to 300 Hz, so a kick doesn't make a whole mix pump. `off` at the bottom |

Under the knobs, the **sidechain** rows let another track duck this one —
see the next section.

Tips: *vocal level* with `thresh` set so the meter moves 3 to 6 dB is a
good start on a voice; *bus glue* on a drum or mix bus at 2 to 3 dB of
reduction holds it together; *parallel* keeps the hits and adds body.
With the mouse, drag the knee across for the threshold and up for a
gentler ratio. Settings save with the song, copy with the chain, and
freeze and export exactly as you hear them.

---

## Sidechain — another sound ducks this one

The classic pumping: every time the kick hits, the bass dips out of its
way. The compressor does it. Instead of listening to its own track, it
listens to another sound — the **sidechain source** — and turns its own
track down whenever that sound is loud.

**Three steps:**

1. Put a compressor on the bass: select the bass track, `h`/`l` to its
   `fx` cell, `Enter`, pick **comp** under **Dynamics**. `v` swaps its
   face for the panel.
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

## EQ — eight bands to shape the tone

Cut the mud from a guitar, add air to a vocal, take the rumble out under a
pad. The EQ has eight bands, and a fresh one changes nothing until you
touch it.

1. Select a track, `h`/`l` to its `fx` cell, `Enter`, and pick **eq**
   under **EQ & filter**.
2. It opens on its face: the curve with a number on each band, and eight
   knobs under it. `v` swaps to the full panel.
3. `j`/`k` picks a band, `h`/`l` moves its frequency (`H`/`L` an octave),
   `1`–`8` jump to a band. `Enter` holds the band: then `j`/`k` picks its
   type, frequency, gain, Q, slope or on switch, and `h`/`l` turns it.
   `Esc` lets go.

| Band | Starts as |
|---|---|
| 1 | A high-pass at 30 Hz, **off** |
| 2 | A low shelf at 120 Hz |
| 3–6 | Bells at 300 Hz, 800 Hz, 2.5k and 6k |
| 7 | A high shelf at 10k |
| 8 | A low-pass at 18k, **off** |

Any band can be a bell, a low or high shelf, a high-pass or low-pass (12
or 24 dB an octave), a notch, a band-pass or an all-pass. A control the
type doesn't use is greyed and says what shapes the band instead — a
high-pass has no gain, so it says so.

**Switching a band on.** An off band is drawn on the curve as a hollow
ring. Turn any part of it — its frequency, its Q, its type — and it
switches on; one `u` takes back the turn and the switch together. `o`
switches the band under the cursor on or off, on the face and the panel.

**With the mouse.** Drag a band's dot across for its frequency and up or
down for its gain (on a high-pass or low-pass, its Q). Once a dot is
picked, the wheel turns its Q. Double-click a dot to switch the band on or
off. Every number in the readout drags too, and a double-click on one
types a value. Right-click a band for its menu.

**See it work.** Play the song with the EQ open and the spectrum shows
behind the curve: what goes in dim, what comes out bright — see
[See the sound go through an effect](#see-the-sound-go-through-an-effect-i).
Factory presets (`w`) include `low cut`, `vocal presence`, `air`,
`de-mud` and `telephone`. The EQ's controls take no LFO or automation
lane yet; `M` teaches one a knob on your controller.

Every track also has a simpler three-knob EQ on its mixer strip, after
its effects — see [The mixer](#the-mixer--every-strip-side-by-side-space4).

---

## Delay — echoes in time with the song

Echoes that land on the beat: a quick slapback, a dotted eighth that
makes one guitar sound like two, dub repeats that run on and on. A new
song already has one on return **B**, at a dotted eighth and all wet, so
turning up a track's `B` send is often all you need.

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **delay** under **Space & time**, and `Enter`.
   On a track it starts 22% wet, on a dotted eighth.
2. It opens on its face: the repeats drawn as they fade. `v` swaps to the
   full panel.

| Row | What it does |
|-----|--------------|
| `mode` | What the repeats sound like: `digital` (clean), `bbd` (a bucket-brigade box: darker the longer it is) or `tape` (with wow and flutter) |
| `route` | Where they go: `stereo`, `ping-pong` (bouncing left and right) or `mono` |
| `sync`, `div` | On: the time is a note value, 1/32 to a whole bar, dotted and triplet too. Off: `time` in milliseconds, 1 ms to 5 s. Switching keeps the time you had |
| `offset` | Moves one side's time against the other's, ±50%, for a wider echo |
| `tmode` | What a change of time does to the repeats: `auto`, `repitch`, `fade` or `jump` |
| `fb` | Feedback, 0 to 200%: how many repeats. Past 100% it sings on its own without running away |
| `freeze` | Holds the repeats going round as they are, with nothing new coming in |
| `locut`, `hicut` | Filters inside the loop, on at 200 Hz and 6 kHz, so each repeat is a little darker and thinner than the last |
| `duck` | Pulls the echoes down while you play and lets them up in the gaps |
| `width` | 0 to 200%: how wide the echoes spread |
| `heads` | Which of the three tape heads play (seven mixes). Tape mode only |
| `wander` | How far the bucket brigade's clock drifts. BBD mode only |
| `mix` | Blend with the dry sound |

Factory presets (`w`): `slapback`, `dotted eighth`, `ping-pong`, `quarter
echo`, `dub`. Tips: `duck` at 30–50% keeps a vocal's words clear and its
echoes in the gaps; `freeze` at the end of a phrase, then automate the mix
down, for a dub throw. With the mouse, drag the first repeat across for
its time and up for the feedback. The panel's keys, and how the modes
differ, are in [Controls](controls.md#effects-trk-fx-tab-and-the-panel-behind-a-slot).

---

## Reverb — put it in a room

A room, a hall, a plate or a spring, around any sound. A new song already
has one on return **A**, so most tracks get their reverb by turning up
their `A` send; put one on a track itself when only that track wants it.

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **reverb** under **Space & time**, and `Enter`.
   On a track it starts 25% wet; on a return, all wet.
2. It opens on its face, with a sketch of its decay (a sketch, and it
   says so). `v` swaps to the full panel.

| Row | What it does |
|-----|--------------|
| `alg` | The space: `plate` (where it starts), `room`, `hall` or `spring` |
| `predly` | A gap before the reverb starts, 0 to 500 ms, so the dry sound speaks first |
| `decay` | How long the tail rings, 0.2 to 20 seconds |
| `size` | How big the space is. It doesn't change the decay |
| `damp` | Darkens the tail: the top falls away above this, 1k to 20k |
| `locut` | Takes the lows out of the reverb, 20 Hz to 1k, so it doesn't muddy the bass |
| `early` | The first reflections off the walls, for a sense of a real room |
| `diff` | How quickly the echoes blur into a smooth wash |
| `mrate`, `mdepth` | A slow movement in the tail, so a long one doesn't ring metallic |
| `width` | 0% is mono, 100% full stereo |
| `mix` | Blend with the dry sound |

Factory presets (`w`): `small room`, `big hall`, `plate`, `vocal plate`,
`ambient wash`, `spring`. Tips: `predly` of 20–40 ms on a vocal keeps the
words clear; raise `locut` to 200 Hz or more on a bus so the reverb never
clouds the low end. A tail rings out fully after the song stops, and then
the reverb rests.

---

## Tape — wow, flutter and a soft top end

The sound of a mix run through a tape machine: warm saturation that never
goes quite clean even when the music is quiet, a little bass bump, and a
gentle wobble in the pitch.

1. Select a track (or the master), `h`/`l` to its `fx` cell, `Enter` (`a`
   if the rack already has effects), **tape** under **Drive & colour**,
   and `Enter`. It starts as a lined-up studio machine at 15 ips.

| Row | What it does |
|-----|--------------|
| `speed` | `7.5 ips`, `15 ips` or `30 ips`: the machine's tape speed |
| `drive` | How hard the sound hits the tape. The middle is the tape's normal level |
| `sat` | How readily the tape saturates |
| `bias` | The machine's bias. Turned well down, quiet sounds barely make it onto the tape and distort — an under-biased, lo-fi sound |
| `wow`, `flutr` | The slow and the fast wobble in the pitch |
| `bump` | The bass bump a tape head adds, 0 to 3 dB |
| `azimth` | Tilts the playback head off true, up to a degree: the top end dulls |
| `hiss` | Tape hiss, off to start. With hiss on, the tape never rests |
| `trim` | The level out, ±24 dB. Greyed while `mkauto` is on |
| `mkauto` | On: the level stays the same whatever you do to the drive |
| `mix` | Blend with the dry sound; it starts fully wet |

Factory presets (`w`): `reel to reel`, `cassette`, `worn tape`, `tape
glue`. Tips: `tape glue` on the master is a light touch that holds a mix
together; `cassette` or `worn tape` on a drum loop or a keys part gives
it age. Settings save with the song, copy with the chain, and freeze and
export exactly as you hear them.

---

## Vintage Sampler 1 — the 12-bit sampler sound

An effect that puts any track through the path a sound took in a late-80s
12-bit sampler: grainy, a little buzzy on quiet tails, dark at the top,
with real aliasing when you push it. Put it on drums, a loop, a whole bus.

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter` (`a` if
the rack already has effects), then **vintage sampler 1** under **Drive &
colour** and `Enter`.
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

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter` (`a` if
the rack already has effects), then **time processor 1** under **Space &
time** and `Enter`. It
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

**Add it**: select the track, `h`/`l` to its `fx` cell, `Enter` (`a` if
the rack already has effects), then **pitch shifter 1** under **Pitch &
voice** and `Enter`. It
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
`Enter` (`a` if the rack already has effects), then **limiter** under
**Dynamics** and `Enter`.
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
   it on the **input** row of `Space+g` — see
   [Choose your input and output](recording.md#choose-your-input-and-output-a-mic-on-your-interface).
2. Select a synth track, `h`/`l` to its `fx` cell, `Enter` (`a` if the
   rack already has effects), **vocoder** under **Pitch & voice**, and
   `Enter`.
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

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **filter** under **EQ & filter**, and `Enter`.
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

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **saturator** under **Drive & colour**, and
   `Enter`. It starts as a tube, 6 dB in.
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

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **gate** under **Dynamics**, and `Enter`. It
   lands first in the chain.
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

1. Select a track, `h`/`l` to its `fx` cell, `Enter` (`a` if the rack
   already has effects), **utility** under **Dynamics**, and `Enter`. It
   lands last, just before a limiter.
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

## Tune — auto-tune that follows your song

Put it on a vocal and it lands every note on your song's notes: gently,
so the voice still sounds like the singer, or hard, for the robot sound
of a thousand records. You don't tell it the key: it already knows.

**Put it on:**

1. Select the vocal's track, `h`/`l` to its `fx` cell, `Enter` (`a` if
   the rack already has effects), then **tune** under **Pitch & voice**,
   `Enter`. It lands first, after a gate.
2. Play the song. The panel shows what Tune is following right now —
   `follows Dm7 · D dorian` — the note it is putting the voice on and how
   far off the voice was (`A3 −18c`), and, where the pane is wide, the
   voice's pitch over the last seconds against the notes it may land on.

**What it follows.** The chord in force on your chord track, with the
scale that chord implies; the chord's own notes pull the voice from
further away than the passing notes, so a note sung between a chord tone
and its neighbour lands on the chord. Before the first chord, and under
"no chord", it uses the song's key. With no key and no chords it uses
every note. To hold it to a key of its own, turn `key` off **follow** to
the key and pick a `scale`. A chord change is heard from its own moment,
not a block later, and round a loop the last moment of the loop keeps
the loop's last chord.

**Play the notes.** Want the voice on exactly the melody you have in
mind? `Enter` on `from` and pick **keyboard** — a MIDI controller, or the
computer keyboard with `Ctrl+K`, even while the vocal's track is the one
selected — or a track with the melody on it, such as the lead synth (it
can be muted). Now the voice lands on whichever held note is
nearest it (in any octave, so never more than six semitones away), the
moment the note starts, and stays there through the small gaps between legato notes. With nothing held, `rest` decides: **pass**
leaves the voice exactly as sung, **key** goes back to the song's notes.
The strip lights the held notes in red.

**Learn a scale.** Press `r`, play the notes of your scale on the keyboard
in any octave, then `Enter`: those notes go on, the rest go out. `Esc`
changes nothing, and `u` undoes it.

**Consonants pass through.** An s, an sh, an f or a breath is left
exactly as sung: Tune lets go the moment it hears one, so nothing lisps
or smears.

**The sounds** (`w`, or the `sound` row):

| Sound | What it is |
|-------|------------|
| `natural` | Lands every note and keeps the singer's vibrato and scoops — the start |
| `gentle` | Slower and looser: only notes sung well off are moved |
| `tight` | Every note landed quickly, still a voice |
| `robot` | The hard snap: no glide, the vibrato gone, a note sung between two flipping between them |
| `steady notes` | Long notes held straight |
| `wide vibrato` | The singer's own vibrato half as wide again |
| `instrument` | A sax, a violin, a whistle, a lead synth |
| `bass line` | A fretless or a sung bass |

**The knobs.** `speed` is how fast a note lands (0 is instant); `flex`
leaves notes sung far off alone; `human` slows the landing on long notes
only; `vib` makes your own vibrato wider or steadier; `warble` chooses
the note from the raw pitch, so a wide vibrato flips between two notes —
the robot's trademark wobble, off unless you want it; `ref A` tunes to a
band that isn't at 440; `range` is where the voice sits — high voice, low
voice, instrument or bass — and sets Tune's small delay (5.1 ms for a
high voice up to 13.4 ms for a bass), which the rest of the mix waits for,
so everything stays in time.

**The note strip** (`n`): the twelve notes, lit where Tune may land, the
chord's notes in the Wingman's colour. `h`/`l` walks it; `Enter` turns a
note **free** (the voice is left alone near it), then **out** (the next
nearest note instead), then back **on**, and a click on a note does the
same; `Backspace` gives it back to the song. Your changes stay over every chord. Each note can take an
automation lane too.

**Instruments and bass.** On a synth's track Tune starts at the
instrument range. It follows one voice: play a chord into it and it
passes the chord through untouched, and the meter says `chord heard ·
passing through · Tune hears one voice`.

Settings save with the song and export exactly as you hear them, and
every change undoes with `u`.

## Pitch editing — fix a recorded vocal note by note

Tune corrects a voice as it plays. To fix a take you have already
recorded — one note flat, a vibrato too wide, a line you want a third
higher — open the take itself and move its notes.

**Open it.** Select the vocal's audio track, `Space+3`, `Tab` to
`[piano roll]` (an audio track shows its clip there), then press `Enter`.
The first time, Phosphor listens to the take (`listening to the take ·
40% · esc stops`); after that it opens at once. The take's notes stand on
the piano roll's key grid as blobs. The pitch you sang runs through them
as a faint line, and the pitch each note sings at now as a bright one. The
rows of your chord track's notes are tinted, so a note off its chord is
easy to see.

**Move notes.**

- `h`/`l` picks the note before or after; `H`/`L` picks a run of notes.
- `j`/`k` moves them a semitone; `{`/`}` an octave; `,`/`.` 5 cents and
  `<`/`>` 25 cents. Or drag a note up or down with the mouse.
- `f` folds the rows to your song's notes: then `j`/`k` steps to the
  chord's next note instead of the next semitone.
- `F` puts the notes picked right on the song's nearest note.

**Correct them all at once** with `Q`, the correct card. Pick what to aim
at (the chords, the key or plain semitones), the **amount** (how far of
the way from where each note was sung to its note: at 80 % a note sung 30
cents flat ends 6 cents flat, still human) and the **drift** (how much of
the wandering and vibrato round each note to keep: 100 % as sung, 0 %
flat). The clip plays the result while the card is up; `Enter` keeps it,
`Esc` puts the notes back.

**The rest.** `~` flattens a note's drift and vibrato in steps (kept,
half, flat). `o` lets its formant move with the pitch, for a chipmunk or a
giant on purpose; by default the voice keeps its own size. `t` cuts a note
in two where its pitch jumps (`h`/`l` to place the cut, `Enter`), `g`
joins notes. `y` copies a note's treatment and `p` pastes it (`P` with its
move too). `Backspace` puts the notes picked back as sung, `X` every note
(it asks). `r` offers the key the take sounds in as the song's key.

**Nothing is lost.** Your recording is never changed: the clip plays a
copy with the notes moved, made in the background, and plays the take as
it was until that is ready. Every change undoes with `u`. A clip with
moved notes shows `≈` after its number on the tracks pane. The edits save
with the song, and export, freeze and bounce play them exactly as you hear
them.

**One voice at a time.** It follows a single voice or a lead line. A take
of chords can only be moved up or down whole, with `j`/`k`: its notes
can't be pulled apart.

---

See also: [Automation and movement](automation.md) · [Instruments](instruments.md) · [Import and export](import-export.md) · [Recording](recording.md)
