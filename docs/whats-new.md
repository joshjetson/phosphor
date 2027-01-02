# Earlier highlights

[Phosphor](../README.md) › Earlier highlights · [All the docs](../README.md#all-the-docs)

These are highlights from earlier releases of Phosphor, kept here for anyone
curious about what came when. The full list of every change is in
[CHANGELOG.md](../CHANGELOG.md).

**On this page**

- [What's new](#whats-new)

---

## What's new

**0.3.182 to 0.3.195.**

- **0.3.195 — Pattern lanes.** Type a rhythm like `bd*2 [~ sn] hh*8` and it
  plays as a clip; change it while the song plays.
  [More…](pattern-lanes.md)
- **0.3.194 — Follow a drum machine's clock.** Phosphor plays in time with
  your gear: tempo, start, stop and song position from any MIDI input.
  [More…](live-performance.md#following-a-clock--play-in-time-with-your-gear)
- **0.3.193 — Effect presets.** Save a reverb, a delay or an EQ as a preset
  and put it on any track in any song — or start from a factory one like
  `big hall` or `slapback`. Dream Synth layers get their own effects, sends
  and hold. [More…](mixing-and-effects.md#effect-presets--keep-a-setting-use-it-in-any-song-w)
- **0.3.188 — Auto chop.** `C` on any clip cuts it onto a sampler's keys by
  the hits it hears. [More…](sampler-and-drums.md#auto-chop--cut-a-recording-onto-keys-or-pads)
- **0.3.186 — Sample from your browser.** Record what the computer plays
  straight onto a track. [More…](recording.md#sample-from-your-browser--record-what-the-computer-plays)
- **0.3.185 — The Dream Synth.** Build your own patches from up to four
  layers of any synth — or your hardware synths — split and layered across
  the keys. [More…](live-performance.md#dream-synth--your-sounds-split-across-the-keys)
- **0.3.184 — The library.** `Space` then capital `L` searches every sound
  in Phosphor as you type. [More…](sounds.md#the-library--search-every-sound-space-then-capital-l)
- **0.3.183 — Presets and favourites.** `w` and `W` save and load your own
  sounds for every song; `*` stars one. [More…](sounds.md#presets-and-favourites--your-sounds-in-every-song-w--spacef)
- **0.3.182 — Swing, groove and note tools.** [More…](editing.md#note-tools--quantize-swing-groove-legato-strum-q--)

**0.3.114 to 0.3.118.** Get the newest with
`cargo install phosphor-studio --locked`.

- ⌨️ **Play your computer keyboard.** `Ctrl+K` and the letters play the
  selected track, laid out like Ableton's and Logic's: `a s d f…` are the
  white keys, `w e t y u…` the black ones. Record with it, keep what you
  played, learn any keyboard layout with `r`. Chords and held notes in
  modern terminals. [More…](setup.md#play-your-computer-keyboard--ctrlk)
- ∿ **An LFO on any knob.** Point at a synth's cutoff, an effect's mix, a
  plugin's control, a fader or a pan, press `~`, and it moves in time with
  the song. [More…](automation.md#lfo--a-knob-that-moves-by-itself-)
- 🔗 **Linked clips.** `D` makes a linked copy; edit one and every copy
  changes. [More…](editing.md#linked-clips--one-clip-in-several-places-d-y)
- 🔁 **Looping clips.** `o` on a clip and its first bars repeat across its
  length — a 3-bar idea against 4-bar sections.
  [More…](editing.md#clip-loop--a-clip-that-repeats-its-start-o)
- 🎼 **A song key.** Pick D dorian and the tracks that follow the scale stay
  in it; the piano roll folds down to just the key's notes.
  [More…](chords-and-scales.md#song-key--keep-every-note-in-the-scale)
- 🥁 **Euclidean rhythms.** One knob spreads hits evenly across a sequencer
  row — the patterns behind grooves all over the world.
  [More…](editing.md#euclidean-rhythms--spread-hits-evenly-with-one-knob)
- ⚡ **Snappier keys.** Fast playing and held keys are handled at once
  instead of one per screen redraw.

**Before that — 0.3.100 to 0.3.113**, the biggest update Phosphor
had had at the time:

- 🔌 **Your plugins, in Phosphor** — VST3 and CLAP, with plugin delay
  compensated and their full settings saved with the song.
  [More…](instruments.md#plugins--clap-and-vst3)
- 🎙️ **Record real audio** — a voice, a guitar, any mic, with loop takes and
  latency corrected for you.
  [More…](recording.md#audio-tracks--record-a-voice-a-guitar-a-mic)
- 💾 **Export** to WAV, MP3 or MIDI, from the app or the command line.
  [More…](import-export.md#export--the-song-as-a-file)
- 🎚️ **Tempo changes and time signatures**, ramps and 7/8 included.
  [More…](arranging.md#tempo-changes-and-time-signatures--the-ruler)
- 🎹 **MIDI files** in and out.
  [More…](import-export.md#midi-files--bring-a-song-in-send-one-out)
- 🔁 **Time-stretch** — loops follow the tempo and keep their pitch.
  [More…](arranging.md#time-stretch--loops-follow-the-tempo)
- 🧱 **Arranging** — sections, track groups and freeze.
  [More…](arranging.md#arranging--sections-groups-freeze)
- 🎼 **A chord track** every part can follow.
  [More…](chords-and-scales.md#chord-track--chords-the-other-tracks-can-follow)
- ✋ **Keep what you just played** without having pressed record.
  [More…](recording.md#keep-what-you-just-played-spacek)
- 🛟 **Saved versions and undo history** you can see and step through.
  [More…](saving-and-undo.md#saved-versions--spaceu)
- 🎲 **Chance** — notes that only sometimes play.
  [More…](editing.md#chance--notes-that-sometimes-play)

Tell us what you think, and what you're making, on
**[the Discord](https://discord.gg/jqp2dR6FCN)**.

---

See also: [Getting started](getting-started.md) · [Keys, A to Z](keys-a-to-z.md)
