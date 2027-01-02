# Saving, undo and your files

[Phosphor](../README.md) › Saving, undo and your files · [All the docs](../README.md#all-the-docs)

How Phosphor keeps your work safe: the copies it saves on its own, going back through every step you made, and where your songs, presets and settings live. Read this before you need it.

**On this page**

- [Saved versions — Space+u](#saved-versions--spaceu)
- [Undo history — Space+z](#undo-history--spacez)
- [Where files live](#where-files-live)
  - [If a settings file gets damaged](#if-a-settings-file-gets-damaged)
  - [How to save and open — the short version](#how-to-save-and-open--the-short-version)
  - [The details](#the-details)

---

## Saved versions — Space+u

Phosphor keeps copies of your song on its own, so a crash, a "quit anyway"
or a save over the wrong thing never costs you the work.

**When one is kept.** Every 5 minutes while the song has changed (not while
recording); every time you save over the song, the file being replaced is
kept as it was; just before a plugin loads; when you answer `y` to "open
anyway?" or "quit anyway?"; and just before you go back to an older one.

**Going back.** `Space+u` lists them, newest first — `today 14:32 · auto`,
`yesterday 23:05 · before Diva`. `j`/`k` to one, `Enter`, and `y` to "Go
back to 14:32? Ctrl+S puts it over neon" (only `y` goes back; `Enter` and
`Esc` leave the song alone). The song as it is now is kept too, and the
song becomes that version, still under
its own name and marked changed: `Ctrl+S` makes it the song, and the song as
it was is in the list as `before restore`. Going back is not an undo step —
it is a list of whole songs, and nothing in it is lost by choosing one.

**Where they are.** Beside the song, in a folder you can see:
`neon.phos` keeps them in `neon.versions/`, each a whole `.phos` named for
when and why — `2026-12-16 14.32.05 auto.phos`. They share the song's
recordings rather than copying them, so they take little room, and saving
never deletes audio a version still uses. In `Space+o` the song comes first
— the cursor starts on it — and `neon.versions/ — older saves` comes last;
opening a version from there goes back to it the same way. A song you have never saved keeps its versions in
`<app dir>/autosave/` until its first save moves them in beside it.

**What is kept.** The newest 20, and the last one of each day for two weeks.

**After a crash.** If Phosphor closed without quitting — a crash, a power
cut, a closed terminal — the next start offers the newest version kept
since the last save: "Phosphor closed unexpectedly · open the 14:32 copy?".
`y` goes back to it, `n` starts as usual.

**In the window version** (`phosphor --gui`), closing the window or
quitting from the Dock asks about unsaved changes, the same as `q`. If the
computer logs out, restarts or shuts down, there is no time to ask, so the
song is kept as a saved version instead.

To list a song's saved versions without opening Phosphor, or to see what
changed against one, use `phosphor --versions` and `phosphor --diff` — see
[Command-line tools](command-line.md#versions--the-copies-phosphor-kept).

A sampler take recorded since the last save lives only in memory until a
save writes it, so a version made before that save names it but cannot
bring its sound back. Save after recording takes you want to keep.

---

## Undo history — Space+z

`u` takes back one step at a time. When the thing you want back is ten
steps ago, `Space+z` lists every step instead, newest first:

```
history · 23 steps · 2 undone
  draw note                     redo  15 s
  move note                     redo  22 s
▶ mute                         ● now  40 s
  print into the clip                  3 min
  take                         saved   5 min
  …
  the song as opened
```

**Going to a step.** `j`/`k` to it (`g`/`G` for the top and bottom) and
`Enter`: the song moves there, as if you had pressed `u` or `Ctrl+R` that
many times, and the status bar says it once — `back 4 steps · a new edit
drops 4`. The jump is not a step of its own: the steps you passed stay in
the list, dimmed above now, and `Enter` on one (or `Ctrl+R`) goes forward
again. A new edit drops them, as it does after `u`. Going forward over a
step that brings a plugin back keeps a [saved version](#saved-versions--spaceu)
first, as loading a plugin always does, and says `loading <name>…`.

**What the rows say.** `● now` is where the song is; `saved` is the step
your last save left; the times are how long ago each step was made (on a
terminal narrower than 70 columns they are left out). The bottom row is the
song as you opened it — or "older steps forgotten" once more than 100 steps
have been made and the oldest have gone.

**Mouse drags are one step each.** Drag a knob, an EQ dot, a fade or a
clip and the whole drag is one row in the list and one `u`, however far
you moved it.

`u` and `Ctrl+R` still step one at a time with the list open, and `Esc` or
`Space+z` closes it. While recording the list is only to look at: `u` still
scraps the pass in progress. For whole earlier copies of the song, not
steps, see [Saved versions](#saved-versions--spaceu) (`Space+u`).

---

## Where files live

Everything phosphor owns — presets, the theme preference, and sessions you have
not given a path of your own — sits in one directory:

| Platform | Application directory |
|---|---|
| macOS, Linux, BSD | `$HOME/.phosphor` |
| Windows | `%APPDATA%\phosphor`, falling back to `%USERPROFILE%\AppData\Roaming\phosphor` |

Set `PHOSPHOR_HOME` to put it somewhere else — a portable install on a USB
stick, or a scratch directory while you are experimenting. It names the
directory itself, not a parent.

Inside it:

```
<app dir>/config.json                    theme preference
<app dir>/presets/<instrument>.json      one user preset bank per instrument
<app dir>/presets/fx-<effect>.json       your presets for one effect (fx-reverb.json, …)
<app dir>/wavetables/                    wavetables you wrote from the Wavetable synth (`w`)
<app dir>/favourites.json                every instrument's favourites, by name
<app dir>/favourites-more.json           starred effect sounds and Dream patches, kept apart so older Phosphors still read the list
<app dir>/dream.json                     your Dream Synth banks and patches
<app dir>/kits/<name>.json               your own drum kits, each with a <name>.samples/ folder of its sounds
<app dir>/samples/                       the folder `a` lists on a sampler pad
<app dir>/sessions/                      the one projects folder — `Space+s` saves into it, `Space+o` lists it
<app dir>/progressions.json              your chord-progression library
<app dir>/practice.json                  practice-room records (clean BPM per drill)
<app dir>/midi-map.json                  what your MIDI controllers' knobs and pads were taught
<app dir>/autosave/                      saved versions of songs never saved, and the notes that spot a crash
```

A sampler path *typed* into the `/` prompt is looked for as you typed it
first, then in the working directory, then in `<app dir>/samples/`, then in
the app directory itself, with `.wav` tried at each step — so `kick` finds
`samples/kick.wav`. A sound chosen from the list needs none of that: the row
carries the whole path.

Recorded takes are the one thing that does not live here. They are written
beside the session that holds them, in `<session>.samples/` — so `myjam.phos`
keeps its recordings in `myjam.samples/`, and the two move together. The
sampler's `a` list puts that folder at the top of itself, so a take is one
`Enter` away from any other pad.

Both of these folders are lists rather than paths to remember: `Space+o`
shows the sessions, `Space+s` saves into that same list, and `a` on a sampler
pad shows the samples. See
[File Picker](controls.md#file-picker--spaceo-spacei-and-a-on-a-sampler-pad) and
[Save Picker](controls.md#save-picker--spaces-and-the-first-ctrls).

### If a settings file gets damaged

Phosphor writes each of these files whole or not at all, so a crash, a
power cut or a full disk never leaves half of one. It also keeps a copy
of your last good settings, practice records and progressions beside them
(`config.json.bak` and so on).

If one of them is damaged anyway — say a hand edit went wrong — Phosphor
never writes over it. It renames it to `config.json.unreadable-<date>`
in the same folder, brings back the `.bak` copy, and the bottom bar says
`settings file was damaged · restored from backup`. With no copy to bring
back it says `… reset, old copy kept`: your old file is still there to
fix by hand. A file Phosphor is not allowed to read (its permissions, or
another program holding it) is left exactly as it is — `… could not be
read · left as it is` — and nothing is saved over it until that is fixed.

### How to save and open — the short version

**To save:** press `Space+s` (or `Ctrl+S` on a song you have never saved). A
list of your projects folder opens with a `name` line under it. Type a name —
just the name, like `myjam` — and press `Enter`. Phosphor adds **`.phos`** for
you and writes the file into the folder shown at the top of that box. From
then on `Ctrl+S` saves that same file instantly, no list.

**To open:** press `Space+o`. The same folder opens as a list — your
projects, by name. `j`/`k` to the one you want and `Enter` opens it. Nothing
to type and nothing to remember.

It is **one folder** for both, and it does not move: `<app dir>/sessions/`,
whatever directory you started phosphor from.

### The details

- A session is one file with the **`.phos`** extension — human-readable JSON.
- You never have to type the extension — saving appends `.phos` to whatever
  you enter (a wrong extension is corrected: `mysong.txt` saves as
  `mysong.phos`), and the picker only lists `.phos` files anyway.
- The save picker asks for a **name**, not a path, and shows you the folder
  it will write into at the top of the box — walk somewhere else and that is
  where it goes. `.phos` is added for you, dim after the cursor.
- After the first save, `Ctrl+S` saves straight back to the same file, no
  list and no question. `Space+s` always opens the picker, for saving a copy
  under a new name or into another folder.
- Names have no other rules — anything your filesystem accepts works, except
  a `/` or `\`, which would mean another folder: for those, press `/` and
  type the whole path. Paths are still honoured exactly as typed there, so
  `ideas/jam.phos` saves into an `ideas` folder.
- A project already in the folder is listed dim while you save, so you can
  see what you are about to sit beside — and `Enter` on one takes its name
  for you. Writing over anything asks first. Full keys:
  [Save Picker](controls.md#save-picker--spaces-and-the-first-ctrls).
- The open picker lists one folder at a time and walks: `Enter` on a folder
  goes into it, `h` comes back out, typing narrows a long list. For a
  project kept somewhere no list would show it, `/` swaps to a typed path —
  the prompt this replaced, and it still resolves the way it always did.
  Full keys: [File Picker](controls.md#file-picker--spaceo-spacei-and-a-on-a-sampler-pad).
- A sampler stores each sound's **path**, never its audio, and both beds —
  the pad map and the zones. A path that has moved keeps its pad rather than
  being dropped: the key goes red and the layer list says `missing`.

The folder a name is saved into and the folder the pickers open on are the
same folder, and it does not depend on where you launched phosphor from:
`<app dir>/sessions/`, made if it is not there yet. It used to prefer a
`sessions/` directory in the working directory when there was one, which
meant the same installation answered one folder from a checkout and another
from anywhere else — a file would be saved correctly and then be missing
from the list, because the save and the list had asked at different moments
from different directories. That rule is gone.

Opening is still forgiving, so nothing saved under it is stranded: a path
typed into the `/` prompt is tried as typed, then against the working
directory, then under the application directory, with `.phos` tried at each
step. `sessions/take3.phos` opens from anywhere, and so does `take3`.

---

See also: [Controls, screen by screen](controls.md) · [Sounds](sounds.md) · [Import and export](import-export.md) · [Troubleshooting](troubleshooting.md)
