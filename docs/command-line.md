# Command-line tools

[Phosphor](../README.md) › Command-line tools · [All the docs](../README.md#all-the-docs)

Things you can do to a song without opening Phosphor: render its stems,
check how loud it is, see what changed between two saves, list the copies
Phosphor kept, and get a summary of what's in it. They work over SSH and on
a Raspberry Pi, open no sound device, and never change the song file.

**On this page**

- [Stems — every track as its own file](#stems--every-track-as-its-own-file)
- [Loudness — will Spotify turn it down?](#loudness--will-spotify-turn-it-down)
- [Diff — what changed between two saves](#diff--what-changed-between-two-saves)
- [Versions — the copies Phosphor kept](#versions--the-copies-phosphor-kept)
- [Info — a song at a glance](#info--a-song-at-a-glance)
- [For scripts — JSON and exit codes](#for-scripts--json-and-exit-codes)

To render the whole song to one file, use `phosphor --export song.phos
song.wav` (or `.mp3`, or `.mid`); add `--range loop` for just the loop
brace (see [Export](import-export.md#export--the-song-as-a-file)).
`phosphor --help` lists every option, and the ones that start Phosphor
itself (`--gui`, `--no-audio`, `--buffer-size`…) are in
[Setup](setup.md#cli-options).

---

## Stems — every track as its own file

```bash
phosphor --stems song.phos                      # into ./song stems/
phosphor --stems song.phos --out ~/mixes        # into ~/mixes/song stems/
phosphor --stems song.phos --format float       # wav24, wav16, float or mp3
```

Left alone, the format is the WAV depth the song's export panel is set
to, or 24-bit WAV if it has none.

```
exporting stems · rendering at 44.1 kHz
out/song1_beat stems
6 stems + Master.wav
0:35 · all start at bar 1, same length
Master.wav · peak −1.6 dBFS · −15.1 LUFS
stems skip the master chain · Master.wav has it
```

You get the same files the export panel's stems make: `01 drums.wav`,
`02 bass.wav` and so on for each track and group, `A rvb.wav` for each
return, and `Master.wav`, the full mix. They all start on the same frame
and are the same length, so they line up when you drop them into another
DAW.

- Each track's stem is after its effects, fader and pan, without its
  sends. Each return's stem holds everything sent to it. Laid side by side
  at full volume, the stems add up to the mix before the master's own
  effects. `Master.wav` has those too.
- A muted track gets no stem. With a solo on, only the soloed tracks do.
- A stems folder that's already there is never replaced: the next one is
  `song stems 2`.
- `Ctrl+C` stops it and leaves nothing behind.
- `--sample-rate 48000` renders at another rate. By default it uses the
  song's own rate.

## Loudness — will Spotify turn it down?

```bash
phosphor --loudness song.phos     # renders the song, writes nothing
phosphor --loudness master.wav    # or an .mp3
```

```
song1_beat_bh2.phos · 0:35 at 44.1 kHz
  integrated      −13.4 LUFS
  short-term max  −10.4 LUFS
  true peak       −1.0 dBTP
  sample peak     −1.0 dBFS
  loudness range  11.5 LU

  Spotify −14         turned down 0.6 dB
  Apple Music −16     turned down 2.6 dB
  YouTube −14         turned down 0.6 dB
  Tidal / Amazon −14  turned down 0.6 dB
  club (−9 to −6)     4.4 dB quieter than a loud club master
```

A song is rendered exactly as `--export` renders it, so the numbers are
the numbers of the file you'd upload. They come from the same meters as the
master's loudness panel and the export card.

- **Integrated** is what the services go by: the whole song's loudness.
- **Short-term max** is the loudest three seconds.
- **True peak** is the loudest point between the samples, which is what
  clips once the song is made an MP3 or AAC. Keep it under −1 dBTP. Above
  that, Phosphor tells you to lower the limiter's ceiling.
- **Loudness range** is how far apart the quiet and loud parts sit.

What each service does to a song quieter than its target: Spotify and
Apple Music turn it up, but only as far as its peaks leave room under −1
dBTP. YouTube, Tidal and Amazon leave it as it is. Louder songs are turned
down everywhere. A club master has no target. It's just compared with the
usual −9 to −6 LUFS.

A mono file is measured as one channel, so it reads 3 dB quieter than the
same sound in both sides of a stereo file, just as it sounds. A file with
more than two channels, such as a 5.1 mix, is refused rather than measured
on its front pair, which would give a wrong number. Measure a stereo mix
of it instead.

## Diff — what changed between two saves

```bash
phosphor --diff old.phos new.phos
phosphor --diff song.phos --version 2    # a kept version against the song
```

```
before  song1_beat.phos
after   song1_beat_bh2.phos

song
  sections intro, verse, chorus, bridge → intro, chorus, verse, bridge
  loop brace bars 1-4 → bars 5-8
audio (added)
  + audio · 2 clips · vocoder
synth
  + vocoder (slot 1)
j106
  automation on volume: 2 → 5 points
wave
  clip moved bar 9 → bar 5 (20 notes)
  automation on f1 cut: 4 → 8 points

song settings changed · 3 strips changed · 1 added
```

First come the song's own settings: tempo and tempo changes, time
signature, key, chords, sections, length, loop brace and sample rate. Then
each strip that changed, in mixer order (tracks, groups, returns, the
master), listing:

- **its place**, when it moved: `moved from 3rd to 1st`. Only the track
  you moved is listed, not every track it passed, and adding a track above
  the others moves none of them.
- **the instrument and its patch.** A different instrument, a different
  patch, or the controls turned on the same patch. Also sampler pads, drum
  kit sounds, a Dream patch, a step pattern, the channel EQ, MIDI effects
  and LFOs. A plugin saves its own state afresh each time the song is
  saved, so when none of its controls moved, the diff says `plugin state
  re-saved (no control moved)` instead of calling it a change.
- **effects** added (`+`), removed (`−`), moved, bypassed, or with
  controls turned, shown in their own units (`cmp thresh −18 → −24 dB`).
- **the mixer:** volume, pan, mute, solo, the group it's in, and each send.
- **clips** added, removed or moved, and in the ones that stayed, their
  length and their notes counted (`clip at bar 5: 12 → 16 notes`). A
  recording that only moved into the song's samples folder, with the same
  sound, says `file moved (same audio)` instead of `audio edited`.
- **automation lanes** added, removed or redrawn.

A strip with nothing changed isn't shown. A track with the same name in
both songs is the same track. Of the rest, a track in the same place on the
same instrument is shown as renamed (`hook (was lead)`).

## Versions — the copies Phosphor kept

```bash
phosphor --versions song.phos
```

```
song1_beat_bh2.phos · 2 kept versions, newest first
  1  2027-01-01 09:12  today 09:12 · saved · 101 KB
  2  2026-12-31 22:05  yesterday 22:05 · auto · 95 KB
compare one with the song: phosphor --diff SONG --version N
```

These are the copies in the song's `.versions` folder (see
[Saved versions](saving-and-undo.md#saved-versions--spaceu)). Number 1 is the newest, so the numbers
move down by one each time Phosphor keeps a new version. A song whose file
has gone still lists its versions: open one in Phosphor to get the song back.

## Info — a song at a glance

```bash
phosphor --info song.phos
```

```
song1_beat.phos
  length   16 bars · 0:32 · saved 2027-01-01 14:00
  tempo    120 bpm · 4/4
  sections intro (bar 1), verse (bar 5), chorus (bar 9), bridge (bar 13)
  rate     44.1 kHz

tracks (4)
  drums          Drum Rack · 808 · 4 clips · 200 notes
  synth          Phosphor Synth · Sub Bass · 4 clips · 48 notes · comp
  j106           Juno-106 · High Strings · 4 clips · 48 notes
  wave           Wavetable · FM Lead · 3 clips · 49 notes · Test Gain

returns (2)
  return A rvb   reverb
  return B dly   delay

  master         0.0 dB · pitch shifter 1, limiter

samples (2, 1 missing)
  song1_beat.samples/import-1.wav
  missing  ~/loops/break.wav

plugins (1, all found)
  Test Gain (Phosphor)
```

It lists every sample file, wavetable and plugin the song uses and
whether it's on this computer. Anything missing is shown in red (no colour
when the output isn't a terminal, when `NO_COLOR` is set, or when `TERM`
is `dumb`). A frozen
track whose audio is missing still plays, live, and the list says so. If a
solo is on, it says who is heard, since that decides which stems get
written.

## For scripts — JSON and exit codes

Add `--json` to `--loudness`, `--diff`, `--versions` or `--info` to get
the same facts as JSON on stdout. Progress and warnings go to stderr, so
they never mix with the JSON.

| Exit code | Meaning |
|---|---|
| 0 | Done |
| 1 | The song or file wouldn't do: not there, damaged, empty. The message says why and what to do. |
| 2 | The options don't make sense together, such as `--json` on its own or two tools at once |
| 130 | Stopped with `Ctrl+C`, with nothing written |

`--diff` exits the way `diff` does, so a script can ask "did anything
change?": **0** the songs are the same, **1** they differ, **2** it couldn't
compare them (a song that won't read, a missing version, or options that
don't make sense).

A song that won't read is never changed. The message points you to its
kept versions.
