# Chords and scales

[Phosphor](../README.md) › Chords and scales · [All the docs](../README.md#all-the-docs)

This page is about harmony: writing the song's chords once and letting your parts follow them,
playing chords with one hand, walking from chord to chord on the Tonnetz, and giving the song a key.
It is for anyone who wants their notes to fit the chords without thinking about it.

**On this page**

- [Chord track — chords the other tracks can follow](#chord-track--chords-the-other-tracks-can-follow)
- [Chord device — one key plays a whole chord](#chord-device--one-key-plays-a-whole-chord)
- [Chordulator — play chords with your left hand, and your right hand can't miss](#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss)
- [Tonnetz — walk from chord to chord, one key a move](#tonnetz--walk-from-chord-to-chord-one-key-a-move)
  - [Layers: every octave a different job](#layers-every-octave-a-different-job)
  - [Why does the same key give a different chord?](#why-does-the-same-key-give-a-different-chord)
  - [Pads: the map under your fingers](#pads-the-map-under-your-fingers)
  - [Grid: every key is a chord](#grid-every-key-is-a-chord)
  - [The chord knob: sevenths, ninths and more](#the-chord-knob-sevenths-ninths-and-more)
- [Arpeggiator — play held notes one by one](#arpeggiator--play-held-notes-one-by-one)
- [Song key — keep every note in the scale](#song-key--keep-every-note-in-the-scale)

---

## Chord track — chords the other tracks can follow

Write the song's chords once, on the ruler, and let your parts play along
with them. Change a chord later and every part that follows it changes too.

Chords on their own make no sound and change nothing: they only matter to
a track that **follows** them. The quickest way: on the chords row, press
**`f`** and the track you're on follows (press `f` again for the next way
of following, described below).

**Writing the chords.** Press **`Space+t`**, then **`j`** twice to the
**chords** row.

- **`a`** types a chord at the cursor: `Cm7`, `F#maj9`, `Bb7b9`, `Dsus4`,
  `C/E` (C over E), or `N.C.` for a rest. The usual other spellings work
  too (`CM7`, `C-7`, `CΔ`, `Cø`). A name it can't read is refused in
  words — `can't read 'Hx' · try Cm7 or F#maj9` — and nothing changes.
- **`r`** listens: play the chord on your MIDI keyboard, watch the bottom
  line name it (`hearing Cm7`), press **`Enter`** to put it at the cursor
  (it needs a MIDI keyboard plugged in — without one, `a` types the chord).
- **`P`** opens a list of saved **progressions** — the chord fx's own
  (2-5-1, gospel, backdoor…) and any you saved yourself — with their chords
  in a key you choose (it starts on the root of the chord at the cursor).
  The bar reads `-- PROG --`; `j`/`k` pick one, `h`/`l` change the key,
  `Enter` puts it in a bar a chord from the cursor, `Esc` cancels.
- A chord lasts until the next one. **`Enter`** holds a chord: `h`/`l`
  move it, **`H`/`L`** move where it ends, `Enter` puts it down.
- **`d`** deletes (it asks), **`y`**/**`p`** copy and paste, **`g`** lets
  the cursor stop on beats, **`u`** undoes any of it.

The top bar shows the chord at the playhead. Copying a stretch of song
with the loop brace (`y`, `x`, `p`) brings its chords along.

**Following them.** On a track, walk with `h`/`l` to the cell after the
arm switch (it shows `fol` when the cursor is on it) and press **`Enter`**
to step through:

- **scale** — notes that aren't in the chord's scale move to the nearest
  note that is.
- **chords** — every note moves to the nearest note of the chord.
- **voicing** — notes you strike together are moved onto the chord with
  the least movement: the lowest note of each struck group goes to the
  chord's bass, the rest to the nearest chord notes above it. A note you
  add to a chord you are holding joins it on a chord note it doesn't have
  yet. A single note on its own follows as in chords.

The track header shows `scl`, `chd` or `vce` while a track follows. A note
keeps its pitch until you let it go, so a long pad doesn't re-strike when
the chord changes. Your recordings keep what you actually played; follow
happens as the track plays, live keys included. Drum Racks and a sampler's
pads never follow — their keys are sounds, not notes — and say so.

The piano roll tints the current chord's notes (and, fainter, its scale)
so you can see where the harmony is. To make the followed notes permanent,
press **`c`** on the `[trk fx]` tab: they are printed into the clip and
following turns off — one `u` brings back both. The chord fx's **key**
knob can be set to *chord track*, so its keys play the chords of the
current chord instead of a fixed key.

Exports and renders play the chords exactly as you hear them, and a MIDI
export writes the followed notes. The chords are saved in the song by
name; songs without them open exactly as before.

A sung part follows the chords too: put [Tune](mixing-and-effects.md#tune--auto-tune-that-follows-your-song)
on a vocal track and it pulls each note to the current chord's notes, with
no setup. Chord marks on the ruler drag along it with the mouse — see
[the ruler](arranging.md#tempo-changes-and-time-signatures--the-ruler).

---

## Chord device — one key plays a whole chord

Put the chord device on a synth and the keys below the split each play a
whole chord of your key: C plays the I, D the ii, E the iii, and so on, as
sevenths to start. Above the split the keyboard plays as usual, so your
left hand comps while your right plays the tune.

1. Select an instrument track, `h`/`l` to its `fx` cell, `Enter` (`a` if
   the rack already has effects), **chord · midi** under **MIDI effects**,
   and `Enter`.
2. To open its panel: `Space+3`, `Tab` to `[trk fx]`, `j`/`k` to the chord
   row, `Enter`. `j`/`k` picks a knob, `h`/`l` turns it, `Esc` goes back.
3. Play below C4. Each key is a chord.

| Knob | What it does |
|------|--------------|
| `root`, `scale` | The key: a root, and `major`, `minor`, `dorian`, `mixo`, `lydian`, `phrygian`, `harm min` or `mel min` |
| `color` | How far up the chord reaches: `triad`, `7th` (where it starts), `9th` or `lush` |
| `voicing` | How the notes are spread: `close`, `drop2`, `rtless a`, `rtless b` (the two rootless forms), `quartal`, `spread` |
| `split` | Where the chords stop and the plain keys start: C4 to start |
| `bass` | The root under the chord an octave down (where it starts), two octaves down, or `off` |
| `strum` | Rolls the notes of each chord, up to 60 ms, like a hand across a guitar |
| `mode` | `scale`: each key a degree of the key. `prog`: the white keys walk a progression — C its first chord, D its second |
| `prog` | The progression `prog` mode walks: `2-5-1`, `gospel v`, `backdoor`, `iv → iv`, `turnrnd`, `halfstep`, `neo loop`, `quality`, or your own |
| `human` | A little looseness in time and velocity, so it sounds played |
| `key` | `knobs` (the `root` and `scale` above) or `chord track`: play in the chord track's chord under the playhead |

Chords move as little as they can from one to the next, so a progression
walks instead of leaping. `e` on the panel opens the progression editor,
where you write or learn your own — see **Progressions** in
[Shortcuts, A to Z](keys-a-to-z.md#shortcuts-a-to-z).

**On a sampler** in keys mode (`K`), one key plays your sample as a whole
chord. The chord device needs notes that are pitches, so a drum kit or a
sampler in pad mode says so and doesn't take it. It can feed the
[chordulator](#chordulator--play-chords-with-your-left-hand-and-your-right-hand-cant-miss)
and the [arp](#arpeggiator--play-held-notes-one-by-one) after it.
Recordings keep the keys you played; `c` on `[trk fx]` prints the chords
into the clip as notes. `y`/`p` copy it to another track, and every change
undoes with `u`.

---

## Chordulator — play chords with your left hand, and your right hand can't miss

Play a chord with your left hand and the chordulator works out what it is.
Every note your right hand plays then moves to the nearest note that fits
that chord, so nothing you play clashes.

1. Select an instrument track, open `[trk fx]` and press **`a`**. Pick
   **`chordulator · midi`**.
2. Play a chord below the split (**C4**). The panel names it, for example
   `Am7`, and lights its keys. The lowest note you hold is the bass, so C
   with E lowest reads `C/E`.
3. Play a melody above the split. Each note moves to the nearest note that
   fits the chord. A tie goes down, and how hard you play is kept.
4. Let go of the chord and it stays, so your left hand is free. The panel
   says `held`.

**What the panel shows.** The chord sits on a keyboard:

- your left-hand keys in the track's colour, and the chord's other notes
  (ones you didn't play) a shade darker;
- the notes your right hand actually sounds, after fitting, in the accent
  colour, and a key you pressed that the fit moved in a dimmer shade of it;
- a dot under every key you're holding: filled when it sounds as you
  played it, hollow when the fit moved it;
- the split, marked over the keys.

Beside the keys, **how it fits** lists the notes the right hand is fitted
to (the chord's scale, or its own notes) and shows what you played next to
what it became, for example `you played B4 D5` and `it sounds C5 D#5`.
If the song has a [chord track](#chord-track--chords-the-other-tracks-can-follow),
a row under the keys shows its chords for the section you're in, with the
current one lit. On a small screen the keyboard gets smaller and the knobs
stay.

The knobs (`Enter` on the chordulator row, then `j`/`k` and `h`/`l`):

- **split** — where the left hand ends. Default C4. With the mouse, drag
  the `▼` over the split along the keys.
- **fit** — **scale** (the default) keeps notes from the chord's scale, so
  passing notes still work. Am7 uses A dorian. **chords** uses only the
  chord's own notes.
- **left** — **sounds** plays your left-hand chord as well. **silent** only
  names the chord and plays nothing.
- **hold** — **on** keeps the chord after you let go. **off** drops it when
  your hand comes up, and then the right hand plays as it is.

One key on its own is a major chord. Two keys a third apart (or a sixth) make
the chord they belong to: C and E is C, A and C is Am. A shape with no chord
name is used as it is, and the panel lists its notes.

A right-hand note keeps its pitch until you let it go, so a long note doesn't
move when the chord changes. If you strike both hands together, the right
hand fits the new chord even when it lands a moment first. No note is ever
delayed.

Recordings keep exactly what both hands played, and the chordulator fits
them again as the song plays. Change a left-hand note in the piano roll and
the melody over it follows. Press **`c`** on `[trk fx]` to print the fitted
notes into the clip for good. Exports and freezes sound exactly like
playback.

`y` on the chordulator copies it with its settings. `p` on another track's
`[trk fx]` pastes it there, and it asks before replacing one that is already
there. The rack holds a chord device, a chordulator, a Tonnetz and an arp,
always in that order, and a [wingman](live-performance.md#wingman-see-another-tracks-keys-while-you-play)
after them, which plays nothing. The chord device can feed the chordulator: one finger makes a
voicing, and your right hand fits to it.

The chordulator only goes on instruments that play pitches. A Drum Rack or
a sampler in pad mode says so and doesn't add it. While a chordulator is on
a track, that track's chord-track follow stands aside, so notes are never
fitted twice.

---

## Tonnetz — walk from chord to chord, one key a move

A Tonnetz is a map of notes laid out so that every triangle on it is a
chord: fifths run across, thirds run up the slopes, and the triangles that
share a side share two notes. Moving to a neighbour changes one note by a
step, so every move sounds smooth, and the Tonnetz effect lets you walk
that map from your keyboard or a pad controller.

1. Select an instrument track, open `[trk fx]`, press **`a`** and pick
   **`tonnetz · midi`**.
2. Play a key in the **C2** octave to start somewhere: one key is its
   major chord, a key with the minor third above it is the minor one.
3. Play keys from **C3** up. Each key is a move, not a note: the chord
   goes somewhere new and sounds while you hold the key. The notes the two
   chords share keep ringing; only the voices that move play again.

The **mode** knob picks how the keys are read: **layers** (the whole
keyboard, the default), **simple** (one octave of moves, repeated),
**pads** (a pad grid) or **grid** (every key a chord of its own). Songs
made before the layers came open in simple and play exactly as they did.

### Layers: every octave a different job

Each octave of the keyboard does one kind of thing, and inside every
octave the keys read the same way left to right, so once you know one
octave you know the pattern of them all:

| keys | layer | what a key does |
|---|---|---|
| A0 – B1 | bass | puts that note under the chord while you hold it (C/E, F/A …). On its own it plays the bass note. Hold two and the newest sounds; let it go and the other comes back |
| C2 – B2 | start | picks a chord to jump to |
| C3 – B3 | moves | the single moves (the table below) |
| C4 – B4 | two-step | the 12 chords the single moves can't reach, so the two octaves cover all 24 |
| C5 – B5 | named | moves with names, counted from the chord: C# the tritone sub, D the V of V, Eb E Ab A the chromatic mediants, F the borrowed iv, G the V7, Bb the backdoor bVII7, C home, F# and B a step round the octatonic and hexatonic cycles |
| C6 – B6 | colour | the single moves again, landing with colour: maj7/m7, add9, sus2, sus4, and G lands on the dominant 7 |
| C7 – C8 | voicing | C/D an octave down/up, C#/D# the inversion below/above, E closer, F wider, F# the next bass, G the chord knob's colour off/on (sevenths on/off when the knob is on triad), G# latch on/off, A back to the chord before, Bb again, B home, C8 everything off |

The voicing keys change how the chord sounds, not your knobs. They reset
when you press play or go home.

On a keyboard with fewer than 88 keys, use its octave buttons to reach
the other layers. The ribbon under the map lights the layer of moves you
last played, so you always know which one the map is showing.

The single moves are the same in every layer that uses them. From C
major, most keys land on the chord with their own name:

| key | move | from C | from Am |
|---|---|---|---|
| C | play the chord again | C | Am |
| C# | slide (S) | C#m | Ab |
| D | major ⇄ minor (P) | Cm | A |
| Eb | up a minor 3rd | Eb | Cm |
| E | L | Em | F |
| F | down a 5th | F | Dm |
| F# | down a minor 3rd | A | F#m |
| G | up a 5th | G | Em |
| Ab | down a major 3rd | Ab | Fm |
| A | relative (R) | Am | C |
| Bb | up a major 3rd | E | C#m |
| B | N | Fm | E |

D, E and A flip the chord between major and minor across one side of its
triangle, and pressing the same one again comes back. The black keys pair
up as mirrors: Eb and F# go a minor third each way, Ab and Bb a major
third.

**Simple.** The first layout, kept for anyone who likes it: keys below
the split (**C4**) pick the chord and every octave above it plays the
single moves.

### Why does the same key give a different chord?

Most Tonnetz keys don't name a chord. They name a move, like "up a
fifth" or "flip to the relative minor", taken from wherever you are now.
The **repeat** knob says what pressing the same key again does:

- **stay** (new Tonnetz devices): the same key plays the chord it took
  you to again, the same notes. Only a different key moves on. In simple,
  every octave above the split is the same key, so G4 after G3 replays.
- **walk**: the same key moves again, so G G G walks round the circle of
  fifths. Songs made before the knob open on walk and sound as they did.

Back (A7) and the cycle keys (F#5, B5) go further each time in both,
because that's their job. Each chord is led smoothly from the one before,
so a chord you reach by another road may sit a few notes higher or lower;
it's still the same chord. Play, a loop coming round and **`g`** start
again from the start chord. On the pads with **stay**, a pad you strike
after letting go of every pad is always the same note. If you want every
key to always play one fixed chord, use **grid**.

Keys struck in the start octave (C2, or under the split in simple) within
30 ms of the first, while it's still down, count as one chord. When you
press one start key, its root and fifth sound at once, and the third
follows within 30 ms unless a second key names the chord (add the minor
third for minor). So a minor chord you roll in never flashes a major
third first; a major chord from a single key just rolls very slightly. A
key struck again always counts as a new press, however fast you play it,
and your sound card's buffer size never changes what you hear.

### Pads: the map under your fingers

With **mode** on **pads**, each pad of a grid controller is a note of the
map: fifths run to the right and major thirds run up. Any three pads that
all touch make a chord, and every chord has the same shape in every key:

- a pad, the pad to its right and the pad above it — **major** (an L);
- a pad, the pad to its right and the pad below that one — **minor**.

Hold one pad for a note, two for an interval, three for a chord, a fourth
for a seventh. The notes are voiced in the low/high range and led from
the last chord, so moving one finger moves one voice. With **repeat** on
**stay**, the first pad you strike with every pad up sounds in the octave
from middle C, so a pad on its own is always the same note.

Tell the Tonnetz which pad is which with the **pads** knob: **lpad** for
a Launchpad in Programmer mode (switch it to Programmer mode first, from
its settings), or **4×4**, **4×8** and **8×8** for grids whose rows count
up from the **first** note (MPK, Maschine, Push's user mode, the Deck).
Or press **`r`** on the panel and hit the bottom-left pad, then the one
above it: the Tonnetz sets both knobs for you, and **`u`** undoes it.

The bottom-left pad plays the start chord's root. The Launchpad's arrow
buttons scroll the grid around the map; play and home put it back. The
map wraps round, so on an 8×8 every chord is already there somewhere, and
scrolling only moves it under your hand. On a 4×4 it changes what you can
reach. Notes from keys that aren't pads play as themselves.

### Grid: every key is a chord

With **mode** on **grid**, every key plays one chord, always the same
one. The key's name isn't the chord's: C4 plays Gm, and F4 plays the start
chord. Each octave of the keyboard is one row of the map: twelve chords,
major and minor in turn, and any two keys side by side share two notes,
so sliding along the keys sounds smooth — except from B to the next C,
where you step onto the next row. The octave above is the row
above on the map, a major third up, so the same key one octave up plays a
different chord, and three octaves up you're back where you started. All
24 major and minor chords are on the keyboard, most of them more than
once, in different registers.

The **start** knob picks the key chord, and **F4** plays it. With start on
C:

| octaves | C | C# | D | D# | E | **F** | F# | G | G# | A | A# | B |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| C1, C4, C7 | Gm | Bb | Dm | F | Am | **C** | Em | G | Bm | D | F#m | A |
| C2, C5 | Bm | D | F#m | A | C#m | **E** | G#m | B | D#m | F# | A#m | C# |
| C3, C6 | D#m | F# | A#m | C# | Fm | **Ab** | Cm | Eb | Gm | Bb | Dm | F |

The six chords of C major (Dm F Am C Em G) sit together on D4 to G4, with
the flat side's chords below them and the sharp side's above. Turn
**start** to move the whole map, or play a chord and press **`G`** to make
it the key chord.

The chord sounds in the octave of the key you play, so C1's keys sound
low and C7's high; the low and high knobs aren't used here. The **keys**
knob says what happens when you hold more than one key:

- **one** (the default): the newest key's chord plays. While your keys
  overlap, the new chord moves as few notes as it can from the last, and
  the notes they share keep ringing. Let go of it and the chord of the key
  you're still holding comes back, like a mono synth. A chord struck on its
  own plays with its root at the bottom. **latch** keeps the last chord
  ringing, and the chords you play after it move smoothly from it.
- **stack**: every key you hold plays its own chord at once, so you can
  layer two or three chords. A note two chords share plays once, at the
  loudness of the key that started it, and letting go of one key never
  stops a note another key still needs. The computer keyboard plays one
  key at a time, so try stack from a MIDI keyboard, or hold a triangle
  with the mouse and play a key.

**chord**, **bass** and **voicing** work as in the other modes, except that
nothing is voiced below C1 from the C1 octave up, and a bass note that
would fall under C1 is left out rather than rumbling. At the top, nothing
sounds above C8: a chord on the highest keys drops the notes that would
pass it an octave, keeping every note of the chord. Pressing
play, a loop coming round or a clip starting stops a latched chord if no
key is down, so a clip of grid chords plays the same from anywhere.

**What the panel shows.** The map itself, with your chord lit in the
middle and its three notes marked. Every triangle a key of the layer you're
on can reach is labelled with that key and its move, so you can see where
each key will take you. The two-step and named layers reach further, so
the map zooms out for them. A line runs back through the last few chords
you walked, and `◆` marks the start chord. Beside the map: the chord in
big letters, what it is counted from the start chord (`bVI of C`), the
move you just made, the path so far, and the notes on a small keyboard,
the ones that moved brightest. Under the map, the layer ribbon, then the
twelve keys of the layer you're on, each with its move and the chord it
plays from here; on **stay** the key you just played reads `↻` (or
`again` where there's room). The title says the repeat setting and which
keys name a chord and which move from where you are. On the pads, the map is your grid, note for note, with
the pads you hold lit and the chord they make named; the triangles one
finger away are tinted, named where there's room. Under everything, a
keyboard the width of the panel lights the exact notes sounding and names
each under its key, with the chord's name above, so a chord you find on
the pads you can learn on a keyboard. On the grid, the map
is your keyboard: one row an octave, named at the left, every triangle
showing its chord and its key, the keys you play lit with their notes.
Under it, a strip of the octaves (each with the chord its F plays) and the
twelve keys of the octave you last played, each with its chord and what
that chord is in the key. A small panel shows the rows around the one you
last played, and one too narrow for the triangles lists that octave's
twelve keys and their chords instead. Click a triangle to play its chord; drag across triangles to
walk with the mouse. Each of the twelve keys in the strip plays its chord
while you hold the mouse button on it.

The knobs (`Enter` on the tonnetz row, then `j`/`k` and `h`/`l`). A knob
the mode doesn't use is drawn dim:

- **mode** — **layers**, **simple**, **pads** or **grid**.
- **split** — simple only: where the start keys end and the move keys
  begin. Default C4.
- **start** — the chord the walk starts from; on the grid, the key chord
  that F4 plays. Default C.
- **low** / **high** — the range the chords are voiced in. Default F3 to F5;
  keep at least an octave and a half between them. Not used on the grid.
- **voicing** — **close** or **drop2** (wider).
- **bass** — **off**, **root** (the chord's root under the range) or
  **lowest** (the lowest voice an octave down, so you hear inversions).
- **chord** — the colour every chord plays in (see below). Default
  **triad**.
- **latch** — **on** keeps the chord ringing after you let go, until the
  next key moves it. Not used with keys on stack.
- **trail** — how many past chords the map draws.
- **pads** / **first** — pads only: the grid's layout and its bottom-left
  note.
- **keys** — grid only: **one** chord at a time, or **stack** every key you
  hold.
- **repeat** — what pressing the same key again does: **stay** plays the
  same chord again, **walk** moves on again (see below). New Tonnetz
  devices stay; songs made before the knob open on walk. Not used on the
  grid.

Panel keys: **`g`** goes back to the start chord, **`G`** makes the chord
you're on the start chord, **`x`** stops a latched chord, **`r`** learns a
pad grid.

### The chord knob: sevenths, ninths and more

The walk moves between major and minor chords. The **chord** knob turns
every one of them into a bigger chord on the same root, so the same moves
play lusher harmony. Turn it while you hold a chord and it changes at
once; the notes the two share keep ringing.

| chord | on C | on Am |
|---|---|---|
| **triad** | C | Am |
| **7th** | Cmaj7 | Am7 |
| **in key** | the 7th each chord has in the start key (below) | |
| **9th** | Cmaj9 | Am9 |
| **11th** | Cmaj9#11 | Am11 |
| **13th** | Cmaj13 | Am13 |
| **6th** | C6 | Am6 |
| **add9** | Cadd9 | Amadd9 |
| **dom7** | C7 | A7 |
| **sus2** / **sus4** | Csus2 / Csus4 | Asus2 / Asus4 |
| **dim** / **dim7** | C° / C°7 | A° / A°7 |
| **ø7** | Cø7 | Aø7 |
| **aug** | C+ | A+ |

**in key** gives every minor chord its m7, and a major chord a dominant 7
when the start key holds its flat seventh, a maj7 when it doesn't. With
start on C: Cmaj7 Dm7 Em7 Fmaj7 G7 Am7. Chords from outside the key follow
the same rule, so D, E, A and B play as D7, E7, A7 and B7, which lead back
into the key, Ab and Eb as Abmaj7 and Ebmaj7, and Db as Db7. With start on
Am it's Am7 Dm7 Em7 Cmaj7 Fmaj7 G7, and E plays E7.

The 11th on a major chord raises the eleventh (Cmaj9#11), because a
plain eleventh clashes with the third. dom7, sus, dim, ø7 and aug set the
chord's quality themselves, whatever the move left. Keys with a colour of
their own (the colour layer, the named V7 moves) keep it. On the pads, the
knob colours three pads that make a chord; more pads play as you hold
them. Voicing key **G7** turns the colour off and back on.

Big chords are voiced like a pianist would. If one doesn't fit the range
it drops its fifth first, then its root when the bass is playing it, and a
drop2 chord closes up. The third, the seventh and the colour note always
stay. A chord never sounds more than six notes, bass included. Stacking
big chords on the grid uses a lot of voices, so give your synth enough
polyphony.

Songs saved with the old **7ths** knob open with **chord** on **triad**
(7ths off) or **7th** (7ths on) and sound exactly the same.

Every time you press play, every time a loop comes round and every time a
clip begins, the walk starts again at the start chord. So a clip of moves
plays the same chords wherever you play it from, printing it with `c` gives
what you heard, and exports sound exactly like playback. If a chord is
ringing at that moment (a key held, or latch on), it carries on as the
start chord instead of stopping. With the song stopped you can wander as
far as you like.

If a chord device or a chordulator sits before the Tonnetz, every note it
plays becomes a move, and the panel's title says so. The sustain pedal works as usual, and
how hard you play each key sets how loud the new notes are.

Like the other MIDI effects, recordings keep the keys you played, `c` on
`[trk fx]` prints the chords into the clip, and `y` / `p` copy the Tonnetz
to another track. It only goes on instruments that play pitches.

---

## Arpeggiator — play held notes one by one

Hold a chord and the arp plays its notes one at a time, in time with the
song: up, down, in the order you played them, or as a pulsing chord.

1. Select an instrument track, `h`/`l` to its `fx` cell, `Enter` (`a` if
   the rack already has effects), **arp · midi** under **MIDI effects**,
   and `Enter`.
2. To open its panel: `Space+3`, `Tab` to `[trk fx]`, `j`/`k` to the arp
   row, `Enter`. `j`/`k` picks a knob, `h`/`l` turns it, `Esc` goes back.
3. `1`–`4` on the panel load a feel at once: *rhodes 8ths*, *dilla 16ths*,
   *wide updown*, *chord pulse*. Each is one `u`.

| Knob | What it does |
|------|--------------|
| `style` | `up`, `down`, `updown`, `played` (the order you pressed them), `chord` (the whole chord, pulsing) or `random` |
| `rate` | How fast, on the song's tempo: `1/4`, `1/4T`, `1/8`, `1/8.`, `1/8T`, `1/16` (where it starts), `1/16T`, `1/32` |
| `gate` | How long each note sounds, 1% to 200% of a step. Past 100% the notes overlap |
| `octaves` | How many octaves the run climbs, 1 to 4 |
| `latch` | `hold`: the run keeps going after you let go, until you play the next chord |
| `vel` | `as played`, or one fixed velocity for every note |
| `swing` | 50% is straight; up to 75% pushes every second note late |
| `human` | A little looseness in time and velocity |

The arp runs last in the MIDI rack, so it can play what a
[chord device](#chord-device--one-key-plays-a-whole-chord), the
chordulator or the Tonnetz makes: one finger, a whole chord, played as a
run. It follows tempo changes. Unlike the other MIDI effects it works on a
drum kit and on sampler pads too — a held hi-hat becomes a roll. Recordings keep the keys you
played; `c` on `[trk fx]` prints the run into the clip as notes. `y`/`p`
copy it to another track, and every change undoes with `u`.

---

## Song key — keep every note in the scale

Give the song a key, like **D dorian**, and any track set to follow
**scale** snaps its notes into that key — no chords needed.

1. **`Space+1`**, then **`l`** to the **`key`** cell next to the tempo.
2. **`Enter`** turns it on. It starts on your first chord's key, or C
   major when there are no chords. The bar reads `-- KEY --`.
3. **`h`/`l`** move the key up or down a semitone; **`j`/`k`** pick the
   scale: major, minor, dorian, mixolydian, lydian, phrygian, harmonic
   minor, melodic minor, locrian, major and minor pentatonic, blues — or
   `off`, at the top.
4. **`Enter`** or **`Esc`** when you're done. One **`u`** undoes the
   whole change.

Then set a track's follow cell to **scale** (see Following them above).
Wrong notes you play — live, recorded or from the sequencer — land on
the nearest note of the key. Your recordings keep what you actually
played; `c` on the `[trk fx]` tab prints the snapped notes when you want
them fixed.

The key is the floor under the chord track: where there's a chord, its
own scale wins; before the first chord and under `N.C.` the key's scale
is used. Drum Racks and sampler pads never snap. [Tune](mixing-and-effects.md#tune--auto-tune-that-follows-your-song)
on a voice follows the same order: the chord track, then the key.

**In the piano roll**, the key's notes are tinted where no chord is. Press
**`f`** to fold the rows down to just the key's notes — `j`/`k` then step
one scale note at a time and `n` draws on them. A row outside the key
that already holds a note stays, its name in red, so nothing is hidden.
**`f`** again unfolds. One thing folding can hide: under a chord whose
scale leaves the key, a faint ghost note (what the track will play after
following) can land on a folded-away row — your real notes always keep
their row.

The key is saved with the song; songs without one open exactly as before.

---

See also: [Playing live](live-performance.md) · [Editing](editing.md) · [Recording](recording.md)
