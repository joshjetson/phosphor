# Sounds: presets, favourites and the library

[Phosphor](../README.md) › Sounds: presets, favourites and the library · [All the docs](../README.md#all-the-docs)

How to keep a sound you made, star the ones you love, and find any sound in Phosphor by typing a few words. For anyone building up their own set of sounds.

**On this page**

- [Presets and favourites — your sounds in every song (w, *, Space+F)](#presets-and-favourites--your-sounds-in-every-song-w--spacef)
- [The library — search every sound (Space then capital L)](#the-library--search-every-sound-space-then-capital-l)

---

## Presets and favourites — your sounds in every song (`w`, `*`, Space+F)

Made a sound you like? Keep it, and use it in any song on this computer.

**Save it.** On the instrument's panel (`Space` `3`, the `[inst]` tab) press
`w`. The preset window opens on that instrument's sounds. `Enter` on the top
row, type a name, `Enter`. That's it — the sound is now in every song.
`W` does the same without the window: it saves over the preset the track is
playing (it asks first), or asks for a name.

**Load it.** In any song, on the same instrument, press `w` and pick it with
`j`/`k` and `Enter`. One `u` takes it back. The patch control then reads
`user: your name`, and so does the track's row.

- Every instrument has presets: every built-in synth, the drum machines, the
  sampler's two globals and your CLAP and VST3 plugins (with the plugin's own
  state, so its samples and modes come back too).
- The list is A to Z. `/` finds one as you type, `n` renames, `d` deletes
  (it asks).
- Effects have presets too — `w` on a reverb, a delay, an EQ… with factory
  ones to start from, and `W` saves yours. In the effects browser, `w` on
  an effect lists its presets, so "reverb · big hall" goes on in one step.
  Effect presets can be starred and show in the favourites and the
  library. See
  [Effect presets](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w).
- Dream Synth patches can be starred too.

**Star it.** `*` on the panel stars the sound it is — the factory patch it is
on, any patch in the big library banks, or your preset — and `*` again takes
the star off. A star never saves anything: if you turned knobs since, the bar
tells you `W` saves your changes. `*` works in the preset window and the add
browser too, and a click on a row's star does the same.

**Find your stars.** `Space` then capital `F` opens the favourites (so does
the Space menu's **favourites** row): every star of every instrument, grouped
by instrument. The add browser's **Favourites** family is the same list.

- `Enter` on a sound of the instrument this track plays loads it here and
  keeps the list open, so you can try the next one.
- `Enter` on another instrument's sound adds a new track with it, after the
  one you are on. `a` always adds a new track. One `u` undoes either.
- `d` takes a star off (it asks). `/` finds by name, bank or instrument.

Stars are kept by name — the instrument, the bank and the patch — so new
banks never move one. If a sound goes away (a preset you deleted or renamed
outside Phosphor), its star turns red and keeps its place until you take it
off. Presets live in `<app dir>/presets/`, favourites in
`<app dir>/favourites.json` (starred effect sounds and Dream patches in
`favourites-more.json` beside it, so an older Phosphor can still read the
first file); all are yours to back up.

---

## The library — search every sound (Space then capital L)

Looking for a sound and don't know which synth has it? Press `Space` then
capital `L` and start typing. The library holds every sound in Phosphor:
every synth's patches (the big library banks too), your presets, the drum
kits (yours too), the effects' sounds and presets (yours too) and your
plugins.

- Type a few words — `warm pad`, `acid`, `dx7 bass`. Each word can match the
  name, the synth or the bank, so `pad` finds patches in the pad banks too.
- Typos are fine: `brsas` still finds the brass.
- The best matches come first: the exact name, then names that start with
  what you typed, then the rest. Your favourites and the synth on this track
  come first among equals.
- `↑`/`↓` move (every letter types, so `j`/`k` do too — use the arrows or
  `Ctrl+J`/`Ctrl+K`). `Tab` narrows the list to synths, drums, effects,
  instruments, your own sounds or your stars.

**Load it.** `Enter` works like the favourites: a sound for the instrument
this track plays loads right here and the library stays open, so you can try
the next one. Any other sound gets a new track after this one. `Ctrl+T`
always makes a new track. An effect's sound (a `flange`, a limiter's `punch`)
goes onto that effect on this track, or adds the effect if the track has
none. One `u` undoes any of them.

**Star it.** `*` stars the sound under the cursor (it never types). With
nothing typed, the library shows what you loaded from it, then your stars.
`Esc` clears the line; a second `Esc` closes. From the add browser's or the
favourites' search, `Ctrl+F` takes what you typed to the library.

See also: [Instruments](instruments.md) · [Live performance (Dream Synth)](live-performance.md) · [Saving, undo and your files](saving-and-undo.md)
