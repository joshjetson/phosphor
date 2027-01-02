# Fingers, the practice room

[Phosphor](../README.md) › Fingers, the practice room · [All the docs](../README.md#all-the-docs)

This page is about Fingers, the piano practice room built into Phosphor. It is for anyone who wants
to drill scales, arpeggios and jazz voicings on a MIDI keyboard and watch their timing get better.

**On this page**

- [Fingers — the practice room](#fingers--the-practice-room)
  - [Getting started](#getting-started)
  - [The drills](#the-drills)
  - [The two modes](#the-two-modes)
  - [The numbers](#the-numbers)
  - [Reading the screen](#reading-the-screen)
  - [Progress](#progress)
  - [Keys in the room](#keys-in-the-room)

---

## Fingers — the practice room

A jazz-piano technique trainer built into the DAW. Press **`Space` then small `f`** on any
instrument track and the practice room opens over it: your MIDI controller
keeps sounding that track's synth — the Rhodes, the DX7, whatever you chose —
while the room listens to what you play and judges it, from the same
microsecond arrival timestamps the recorder uses. Close it and you're back in
the session; nothing you had going is touched.

Everything in the room is **generated, in any key** — no canned lesson
content. The fingerings are the published standards (verified against
conservatory charts), and they're drawn **on the keys**: every target key
lights up with the finger number that belongs on it, 1 = thumb through
5 = pinky, each hand in its own colour.

### Getting started

1. Add or select an instrument track (`Space` then small `a` if you don't have one).
2. Press `Space` then small `f`. The drill list opens.
3. Pick **major scale · C** (the top row), leave it on **RH** and **wait**
   mode, and press `Enter`.
4. Play the scale on your controller. Time stops until you play the right
   note — wrong notes flash, right notes advance. The on-screen keyboard
   shows the next key and the finger to use.
5. When a rep is clean, it rolls straight into the next. Three clean reps in
   a row and the tempo climbs 5 BPM on its own. That's the whole game.
6. When wait mode feels easy, press `w` for **flow**: a metronome rolls and
   every note is judged against the beat — early, late, or on it.

### The drills

| Drill | What it teaches | Level |
|-------|-----------------|-------|
| Major scales (12 keys) | The standard fingerings; thumb-under technique | 1 |
| Harmonic minor scales (12 keys) | Same, with the raised-7th colour | 2 |
| Chromatic scale | The French fingering: 3 on every black key | 2 |
| Hanon no. 1 | Finger independence; the weak 4-5 pair | 2 |
| Major arpeggios | Arm-led hand shifts across octaves | 3 |
| Shell 2-5-1 (cycle of fourths) | Root-3-7 voicings; one voice moves per change | 3 |
| Charleston comp | The first jazz comping rhythm: beat 1 + and-of-2 | 4 |
| Bebop dominant scale | The 8-note scale; chord tones land on downbeats | 4 |
| Rootless 2-5-1 (cycle of fourths) | Bill Evans A/B voicings near middle C | 5 |
| 6th-diminished chords | Barry Harris' moving stairway, harmonized | 5 |
| Enclosures on 3rds | Surround the target, land it on the beat | 5 |

The jazz drills default the click to **beats 2 and 4** — the click is the
drummer's hi-hat, and beats 1 and 3 are yours to feel. `c` cycles the click
through every-beat, 2&4, and off.

### The two modes

- **wait** — time stops until you play the right note. Chords wait for every
  voice to be down. Learn the shapes and the fingerings here.
- **flow** — the metronome rolls (with a four-beat count-in) and every note
  you play is judged against the grid within a ±90 ms window: on it, early,
  or late, each hit marked as it lands.

### The numbers

After every rep the room reports:

- **bias** — your average signed timing error. Negative means you rush,
  positive means you drag.
- **spread** — how consistent you are around your own bias. A steady player
  with a lean beats a wobbly player centred on the beat.
- **evenness** — the variation of the gaps between your notes, as a
  percentage. Conservatory hands measure about 7%; below 8% is what
  "perfectly even" sounds like to a listener.

Each number is in the on-time colour when it's good and the off-beat colour
when it isn't (the colours themselves follow your theme; the key under the
rep strip shows them).

### Reading the screen

- The **WAIT** or **FLOW** tag next to the drill's name says which mode is
  running.
- Above the keys, one word says how the note you just played went:
  **PERFECT**, **GOOD**, **EARLY 34ms** or **LATE 41ms**. Between reps it
  says how the whole rep went, like `CLEAN ✓ 16/16`, or why it wasn't
  clean, like `1 wrong note`. A tempo step (`+5 → ♩=97`) and a new best
  get a tag of their own.
- The keys you should play now are lit in your hand's colour, with the
  finger number on them; the labels under the hands show which colour is
  which hand. A key you press turns the on-time colour if it's right and
  the wrong-note colour if it isn't. A dot under a key means it's down.
- Played notes in the row above the keys take their verdict's colour: on
  time, near the edge, early or late, or wrong or missed. A one-line key
  under the rep strip names each colour.
- In **flow**, a field of small dots near the bottom shows where each note
  landed around the beat: early to the left, late to the right, on the
  beat in the middle. Dots bunched to one side mean you rush or drag; a wide spread
  means you're uneven. The last rep's dots stay up, dimmed, until you play
  the next one.
- The pips (`●●○`) count clean reps toward the next tempo step. The tempo
  bar runs from the drill's starting tempo to its goal, lit up to your
  record, with a dot where you are now.
- In the drill list, each drill shows that bar and twelve dots for the
  keys, in the order `<` and `>` walk them. A filled dot means that key
  has a record.

On a small screen the room keeps the drill, the verdict, the targets and
the keys, and drops the hands, the bar and the hints.

### Progress

- **Three clean reps in a row → the tempo climbs 5 BPM automatically.**
- Your **best clean tempo is saved per drill, per key, per hand** in
  `~/.phosphor/practice.json` — that number is your progress bar, and next
  session each drill starts at your record, not back at the floor.
- `<` / `>` walk the key through the **circle of fourths** (C → F → Bb …),
  the order jazz players practice all twelve keys in.

### Keys in the room

| Key | Action |
|-----|--------|
| `Space` then small `f` | Open the room (on an instrument track) |
| `j` / `k` | Choose a drill |
| `<` / `>` | Walk the key, in fourths |
| `h` | Cycle hands: RH → LH → hands together |
| `w` | Toggle wait / flow |
| `c` | Click: every beat → 2&4 → off |
| `[` / `]` | Tempo down / up 5 BPM |
| `Enter` | Start / stop the drill |
| `Esc` | Stop the drill; again to leave the room |

While the room is open, your keys and clicks stay in it: nothing reaches
the song behind it until you leave.

---

See also: [Setting up](setup.md) · [Instruments](instruments.md) · [Shortcuts, A to Z](keys-a-to-z.md)
