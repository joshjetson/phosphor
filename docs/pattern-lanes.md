# Pattern lanes

[Phosphor](../README.md) › Pattern lanes · [All the docs](../README.md#all-the-docs)

Type a rhythm as a line of text and it plays, in time, on a track. The text
is the mini-notation of [Strudel](https://strudel.cc) and
[TidalCycles](https://tidalcycles.org), the live-coding tools: if you have
written `bd*2 [~ sn] hh*4` there, it means the same here.

**On this page**

- [Pattern lanes](#pattern-lanes)
  - [Type a pattern — `"`](#type-a-pattern--)
  - [The notation](#the-notation)
  - [What the words play](#what-the-words-play)
  - [Change it while the song plays](#change-it-while-the-song-plays)
  - [Print it to notes — `c`](#print-it-to-notes--c)
  - [What is not read yet](#what-is-not-read-yet)

---

## Type a pattern — `"`

1. On the tracks pane (`Space+2`), select a drum or instrument track.
2. Press `"` (the double quote — Strudel writes its patterns in quotes).
   A field opens and the bottom line says `-- PATTERN --`.
3. Type a rhythm, for example `bd*2 [~ sn] hh*4`. Under the field it says
   how it plays (`7 notes a bar`), or, in red, what is wrong and where:
   `` `]` without `[` at col 9 ``.
4. Press `Enter`. A new clip plays the pattern from the playhead's bar,
   four bars long, repeating. `Esc` closes the field and changes nothing.

**One cycle is one bar.** The clip loops one time round the pattern, so
stretching it on the lanes (hold it with `Enter`, then `Shift+L`) plays it
for longer. Unlike Strudel, a pattern does not play forever: it plays for
as long as its clip.

On a clip, `"` opens that clip's own pattern to change. On a clip of notes
you drew or played, `Enter` asks first — `replace clip 3's 14 notes with
the pattern?  y/n` — and `n` keeps them. `Space` then `"` does the same from
anywhere, and `"` in the piano roll edits the clip it shows.

A pattern clip's number on the lanes is followed by its text,
`3 "bd*2 [~ sn]`, and its notes in the piano roll are greyed: they come
from the text. Every change is one step of `u`; `y`/`p`, `d` and linked
copies (`D`) carry the pattern with the clip, and the song file keeps it.
Exports, freezes and bounces play exactly what you hear. A song opened in
Phosphor 0.3.194 or older plays the pattern's notes; saved again there,
it keeps the notes but loses the pattern's text.

## The notation

| Write | It plays |
|-------|----------|
| `bd sn hh` | steps that share the bar, a third each |
| `~` or `-` | a rest |
| `[bd sn]` | a group squeezed into one step |
| `<bd sn cp>` | one of them a bar, in turn |
| `bd*2` / `bd/2` | twice as fast / half as fast (over two bars) |
| `bd!3`, `bd !` | three steps of it; a `!` alone repeats the step before |
| `bd@3`, `bd _ _` | a step three long; `_` holds the step before |
| `bd?`, `bd?0.3` | sometimes dropped — half the time, or 30% of the time |
| `bd(3,8)`, `bd(3,8,2)` | a Euclidean rhythm: 3 hits over 8 steps, turned by 2 (up to 64 steps) |
| `bd(-3,8)` | the same rhythm's gaps instead |
| `bd, hh*4` or `[c3,e3,g3]` | at the same time: layers, or a chord |
| `bd . hh hh` | groups without brackets: `[bd] [hh hh]` |
| `bd:1` | the kit's second kick (`sn:1`, `hh:1` the second snare, pedal hat) |

Numbers after `*` `/` `@` and `?` can have decimals (`*1.5`). `<>` and `?`
count bars from the clip's start, so moving a clip never changes what it
plays, and a dropped note is the same every time the song plays — a pattern
with `?` in it varies over four bars, then repeats.

Pasting from Strudel works: `s("bd*2 sn")`, `sound('…')` and `note("c e g")`
are read as what is inside the quotes. Euclidean rhythms are spread
exactly as Strudel spreads them, so `bd(3,4)` is `x x x .` — the step
sequencer's Euclid knob follows Toussaint's paper instead and draws
`x . x x`.

Steps need a space between them: `60*1e9` is refused at the `e` rather
than read as a second note. A pattern is at most 1,000 characters, with
brackets at most 64 deep.

## What the words play

- **On a drum track** a word names a sound: `bd` (kick), `sn` or `sd`
  (snare), `hh` (closed hat), `oh` (open hat), `ph` (pedal hat), `cp`
  (clap), `rim`, `lt` `mt` `ht` (toms), `cr` (crash), `rd` (ride), and
  `cb` (cowbell) on kits laid out on General MIDI. The kit says which pad
  plays it, so `bd` is the kick on every kit. A kit without a sound says so:
  `this kit has no low tom · try bd sn hh oh cp rim cr`.
- **On an instrument** a word is a note: `c3`, `eb4`, `f#2`, `cs3`. With no
  octave, octave 3: `c` is C3, the C below middle C (C4).
- **A number is a MIDI note** everywhere: `36` is the kick on a General MIDI
  kit, `60` is middle C.

Every note plays at velocity 100.

## Change it while the song plays

Press `"` on a playing pattern clip, change the text, press `Enter`: the old
pattern plays to the end of its bar and the new one starts on the next bar
line — `clip 3's pattern lands at bar 9 · u puts the old one back`. While
the text is wrong, the old pattern keeps playing.

## Print it to notes — `c`

In the piano roll of a pattern clip, `c` prints it: the clip keeps its notes
and becomes an ordinary clip you edit by hand. On a held clip `c` does the
same (on a linked copy, the first `c` unlinks it, as always). `u` takes a
print back.

Anything else that changes a pattern clip's notes prints it too — recording
onto it, a quantize, a shrink that hides some of it — because the text would
no longer say what plays. `"` on such a clip still offers its old text.

## What is not read yet

Polymeter `{}`, random choice `|`, ranges `..`, patterned numbers such as
`bd*<2 3>`, velocity and the function chains after a Strudel pattern
(`.fast(2)`, `.gain(…)`) are not read; each is refused by name, never
skipped silently.
