# Import and export

[Phosphor](../README.md) › Import and export · [All the docs](../README.md#all-the-docs)

How to get music out of Phosphor and into it: exporting the song or its
stems as sound files, bringing in a WAV or MP3, and reading and writing
MIDI files.

**On this page**

- [Export — the song as a file](#export--the-song-as-a-file)
  - [Stems — every track as its own file](#stems--every-track-as-its-own-file)
- [Import a WAV or MP3 — a sound file on a track (Space+i, I)](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i)
- [MIDI files — bring a song in, send one out](#midi-files--bring-a-song-in-send-one-out)

---

## Export — the song as a file

Press **`Space`** then small **`b`**, then **`Enter`**. The song is written to
`~/Music/Phosphor/<song name>.wav` — a 24-bit WAV, from bar 1 to the end
of the last clip (or to the song's end mark, when it has one — see
[Sections](arranging.md#sections)), with the reverb and delay tails left to ring out (until
the mix is silent, for at most 10 seconds — the card says if it had to cut
one). The result card says where the file went, how long it is, its loudest
peak and how loud it is in LUFS (the number streaming services use); `Enter`
goes back to the settings, `Esc` closes.

The panel opens on **▶ export**, so most of the time that is all there is
to it. To change something, `j`/`k` picks a row and `h`/`l` changes it:

| Row | Choices |
|-----|---------|
| `what` | **song** (bar 1 to the end — the end mark, when there is one — then the tail) or **loop brace** (exactly the brace, no tail — notes already held when the brace starts are still heard) |
| `files` | **one mix**, or **stems** — see [Stems](#stems--every-track-as-its-own-file) below. Not shown for midi |
| `format` | **wav 24-bit** · **wav 16-bit** (dithered, for CDs) · **wav 32-bit float** · **mp3** · **wav + mp3** (both from one render) · **midi** (the notes, not the sound — see [MIDI files](#midi-files--bring-a-song-in-send-one-out)) |
| `mp3` | 320, 256, 192 or 128 kbps — shown only when the format has an MP3 |
| `rate` | the song's own rate, 44.1 kHz or 48 kHz — not shown for midi |
| `to` | `Enter` opens a list on **▶ export here as …**: `Enter` there uses that name; `↓` to a folder and `Enter` walks in, keeping the name; type to change the name. There is no `/` typed path here — the list reaches every folder |

- **What you hear is what you get.** Muted tracks stay muted and a solo
  stays soloed — the panel warns you when any are. The metronome and the
  count-in are never in the file.
- **Nothing is overwritten without asking.** If a file is already there,
  it asks — `Overwrite song.wav and song.mp3?  y/n` for the pair. If any
  samples or recordings are missing (drawn red), it asks before exporting
  with them silent, and an audio export asks the same about plugins that
  will not load — `2 plugins missing (drawn red) — export without them?  y/n`.
  A track playing frozen audio that is up to date does not count. The
  headless export says so and goes on.
- Frozen tracks ring out in an export as they do when you play.
- **`Esc` cancels** and writes nothing; an older file of the same name is
  left exactly as it was. Quitting during an export does the same.
- The song keeps its export settings and its file name, so the next export
  is just `Space` then small `b`, `Enter`. The folder you picked is remembered for every
  song.
- An export plays the song faster than real time, on its own; playback
  pauses where it is while it runs, and you cannot export while recording.

### Stems — every track as its own file

For mixing somewhere else, or handing the parts to someone who mixes:
`Space` then small `b`, set `files` to **stems**, `Enter` on **▶ export**. You get a
new folder, `<song> stems/`, holding:

- `01 Drums.wav`, `02 Bass.wav`, … — each track you can hear, after its
  own effects, fader and pan. A **group** is one file: its tracks through
  the group.
- `A rvb.wav`, `B dly.wav`, … — each return something sends to, as its
  own file. The track files are dry: their reverb is in the return's.
- `Master.wav` — the whole mix, exactly as a normal export makes it.

Every file starts at bar 1 (or the brace's first bar) and is the same
length, so dropped into any DAW at the start they line up. They skip the
master's effects and its limiter — `Master.wav` has them — so the stems
added together are the mix before the master.

- A muted track, group or return gets no file. With a solo on, only the
  soloed tracks do (and the returns). A track with nothing on it gets none,
  and nor does an external synth: it plays in the room, not in the file.
- An existing folder is never touched: the next one is `<song> stems 2/`,
  and the `to` row shows which before you press `Enter`.
- One render makes them all, with one progress bar. `Esc` cancels and
  leaves no folder and no file.
- In a 16- or 24-bit format, a stem louder than full scale is clipped in
  its file (the limiter is not on stems); the card names it, and wav
  32-bit float keeps it whole.

**Without the screen** — over SSH, on a Raspberry Pi, or in a script:

```bash
phosphor --export song.phos song.wav        # or song.mp3, or song.mid
phosphor --export song.phos chorus.wav --range loop
phosphor --export song.phos song.wav --sample-rate 44100
```

It replaces the file if it is there, and renders at the song's own rate —
the one it was last played at, which the song keeps when you save — so it
writes the same file the export panel would (a song saved by an older
Phosphor renders at 48 kHz). An `.mp3` uses the song's saved bitrate.
`Ctrl+C` stops it and writes nothing. The stems, a loudness check and more
work from the command line too: see [Command-line tools](command-line.md).

---

## Import a WAV or MP3 — a sound file on a track (Space+i, `I`)

Bring a drum loop, a vocal, a sample pack's one-shot or a bounce from
another DAW straight onto an audio track.

1. **Put the cursor on an audio track** (or on any track — a new one is
   made for the file) and move the playhead to where it should start.
2. **`Space+i`**, or **`I`** on the tracks pane. The list shows the
   `.wav`, `.mp3` and `.mid` files in the folder; walk to yours (`h` goes
   up a folder, `/` types a path) and press **`Enter`**.
3. Or **drag the file from your file manager onto the terminal window** —
   or onto the window version's window (`phosphor --gui`). Drop several
   and each gets a track of its own.

The bottom bar shows how far it has got (`importing vox.mp3 · reading
43% · esc stops`); **`Esc`** stops it and nothing is added. The song keeps
playing while it reads.

**Where it lands.** On the grid line at or before the playhead (exactly
at it with snap off). On the audio track you are on, if nothing is already
there; otherwise on a new audio track just below, named after the file.
An import never cuts or covers a clip you already have.

**Loops follow the tempo.** Only what is plainly a loop comes in synced,
so it plays in time with your song at its tempo, and the bar says what it
heard: `imported break · 2 bars at 92, synced · w`.

- A file that says its tempo in its name, like `break_92bpm.wav`, follows
  the tempo: by `beats` if it is a beat, by `smooth` (which keeps a held
  sound whole) if it is chords, a pad or a voice.
- A beat that is a whole number of bars long follows by `beats`.
- Anything else plays as it is, for as long as it lasts — an eight-second
  pad is never sliced just because it happens to be four bars at 120.
  `w` on the clip syncs it later, from the tempo it heard.

Your song's tempo is never changed.

**It's a clip like any other.** Move it, trim it, copy it with `y`/`p`, cut
it with the razor, turn it up or down with `j`/`k` on the locked clip (or
drag its dB tag — see [Clip gain](recording.md#audio-tracks--record-a-voice-a-guitar-a-mic)).
`C` on it chops it onto a sampler's keys — see
[Auto chop](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads).
One `u` takes the whole import back — the new track too — and `Ctrl+R`
puts it back.

- **Your file is never changed.** The song keeps its own copy in
  `<song>.samples` beside it (before the first save, in a scratch folder
  the save moves it out of), so the project opens anywhere.
- A file at another sample rate than the song's is converted once, with
  a high-quality filter, as it comes in. Mono stays mono; a file with more
  than two channels keeps its first two.
- WAV (16-, 24- or 32-bit, any rate) and MP3 import. FLAC, AIFF and OGG
  can't be read yet — save them as WAV first. A WAV that is cut short
  (a crash, a copy that did not finish) brings in what is there, and the
  bar says the file was cut short.
- Up to an hour per file at 48 kHz: the sound is held in memory while you
  work, as a recording is. A longer file is refused before it is read
  (`longer than an hour at 48k · split it first`), and a converted file
  never needs room for two copies of itself.
- If the song's copy goes missing, the clip keeps its place, drawn red and
  silent, and the song says so when it opens.
- An export plays it exactly as you hear it, and so does a bounce. (An
  audio track has nothing to freeze: it already plays audio.)

---

## MIDI files — bring a song in, send one out

A MIDI file (`.mid`) holds the notes of a song, not its sound. Every DAW
reads and writes them, and the internet is full of them.

**Bring one in — `Space+i`.** A list of the `.mid` files in your projects
folder opens, with the audio files beside them (see
[Import a WAV or MP3](#import-a-wav-or-mp3--a-sound-file-on-a-track-spacei-i);
`/` types a path instead). Pick one and press `Enter`:

- Each part of the file becomes a track, with one clip holding its notes,
  mod wheel, pitch bend and pressure (the channel's, and each key's on
  its note).
- Each track gets the nearest sound Phosphor has: a piano on the DX7, strings
  on the Juno, an electric piano on the Rhodes, and so on. Drums (channel 10) go on a
  Drum Rack, on the kit the file asks for. A part with no sound named plays
  the Phosphor Synth. Change any of them as usual afterwards.
- The music goes in at the bar the playhead is on, after your other tracks.
- **Into an empty song**, the file brings its tempo and time signatures.
  **Into a song with music in it**, your tempo stays, and the bottom bar
  says what the file's was ("kept your 120 bpm · the file's was 96").
- One `u` takes the whole import back out — every track, and the tempo if
  it came in. `Ctrl+R` puts it back.

**Open one as a new song — `Space+o`.** The open list shows `.mid` files
beside your projects. `Enter` on one closes the current song and opens the
file as a new one — 120 BPM and 4/4 unless the file says otherwise, the
loop brace off. It has no project file yet: `Ctrl+S` offers the `.mid`'s
name for one, so the `.mid` itself is never written over. If the song you
had open has changes you have not saved, `Space+o` asks first
(`Unsaved changes — open anyway?  y/n`), whatever you are opening.

**Send one out — `Space` then small `b`, format `midi`.** Set the `format` row to
**midi** and press `Enter` on `▶ export`. You get a standard (type 1) MIDI
file another DAW can open: a named track per instrument, the tempo and time
signatures, and the notes, mod, bend and pressure exactly as they play —
the whole song or just the loop brace — a note held into the brace starts
at its first tick, and the mod wheel and bend come in at the values they
had there. As with audio, muted tracks are left out and a solo is
honoured; audio tracks are sound, not notes, so they are left out too and
the card says so. Running patterns are written as notes. A
**stopped** pattern, or a track whose MIDI effects (arp, chords) change
what it plays, is named on the result card rather than quietly left out —
print the effect into the clip first (`c` on the effect chain) if you want
its notes. Without the screen: `phosphor --export song.phos song.mid`.

---

See also: [Recording](recording.md) · [Arranging](arranging.md) · [Mixing and effects](mixing-and-effects.md)
