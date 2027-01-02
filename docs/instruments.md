# Instruments

[Phosphor](../README.md) › Instruments · [All the docs](../README.md#all-the-docs)

Every synth built into Phosphor, how many patches each one has, and how to
play the ones with controls of their own. It ends with the CLAP and VST3
plugins you already own. The drum rack and the sampler have a page of their
own.

**On this page**

- [Instruments](#instruments)
  - [Synthesizers](#synthesizers)
  - [The Juno-106](#the-juno-106)
  - [The B3 organ](#the-b3-organ)
  - [The CS-80](#the-cs-80)
  - [The Wavetable](#the-wavetable)
  - [Sampler](#sampler)
  - [Patch Highlights](#patch-highlights)
- [Plugins — CLAP and VST3](#plugins--clap-and-vst3)

---

## Instruments

### Synthesizers

| Instrument | Type | Voices | Patches | Description |
|-----------|------|--------|---------|-------------|
| **Phosphor Synth** | Wavetable / vector | 8 | **229** | Four oscillators with vector mixing, 16 wavetables, per-oscillator wave sequencing, Moog-style ladder, 6-slot mod matrix, keymapped drum patches |
| **Wavetable** | Wavetable | 8 (up to 16) | **100** | Two oscillators on 49 tables of our own, every warp, unison with spread, sub and noise, two filters in series or side by side, three envelopes, four LFOs you can draw, four macros, a 32-slot mod matrix you route by picking up a source; import your own tables, edit them frame by frame |
| **DX7** | FM | 16 | **1,024** | All 8 original factory cartridges (`ROM1A`–`ROM4B`, 256 voices) plus 24 themed banks (768 more voices across electric pianos, basses, brass, strings, pads, leads, organs, bells, mallets, plucks, percussion, orchestra, textures and electro) |
| **Jupiter-8** | Analog poly | 8 | **64** | All 64 factory patch names, full 32-control panel, two envelopes |
| **ARP Odyssey** | Duophonic | 2 | 44 | Complete 59-control front panel, all three filter revisions (4023/4035/4075), ADSR *and* AR envelopes, sample and hold |
| **Rhodes** | Physical model | 16 | 26 | Tine and tonebar as a coupled fork, inharmonic cantilever modes, nonlinear magnetic pickup |
| **B3 Organ** | Tonewheel organ | all keys | 28 | 91 tonewheels on the instrument's own gear ratios, two manuals and pedals with nine drawbars a set, key click, single-trigger percussion, the scanner vibrato and chorus, expression and drive, and a Leslie with a spinning horn and drum |
| **Juno-60** | DCO poly | 6 | **56** | All 56 factory patches, read off Roland's patch charts; complete 25-control front panel measured against the hardware |
| **Juno-106** | DCO poly | 6 | **640** | All 128 factory patches in the instrument's own bytes plus 512 more in 12 banks by sound (bass, lead, pad, strings, brass, keys, organ, pluck, bells, synth, arp/seq, perc/fx); every envelope, LFO and filter move worked out the way its CPU does, 236 times a second; the bass-boosting high-pass; POLY 1, POLY 2, unison and portamento |
| **Little Phatty** | Mono Moog | 1 | **100** | Continuously morphing oscillators (triangle→saw→square→pulse, band-limited at every position in between), hard sync, 1/2/3/4-pole ladder, pre- and post-filter overload, the one-bus mod matrix with its spare destination, glide, and the three keyboard priorities |
| **Prophet-6** | Analog poly | 6 | **1,000** | 500 factory programs plus 500 more in 5 themed banks (`leads & bass`, `motion pads`, `bass & pluck`, `brass & pads`, `motion & fx`). Morphing oscillators with a triangle sub, resonant high-pass *and* SSM2040-lineage low-pass in series, poly mod (filter envelope and oscillator 2 into oscillator 1's frequency, shape and width and into both filters, at audio rate), per-oscillator slop, unison with chord memory, aftertouch, analog distortion |
| **CS-80** | Analog poly | 8 × 2 | **742** | Two complete synthesizers on every key, each with a high-pass and a low-pass filter and the IL-AL filter envelope; key-by-key after touch, the ribbon, the sub oscillator, the ring modulator and the chorus/tremolo; the owner's manual's 22 factory voicings read from its chart (11 patches, Channel I beside Channel II), 16 of Phosphor's own, and 715 more in 18 banks by sound (brass, strings, pads, leads, basses, keys, plucks, percussion, sequences, effects) |
| **TEO-5** | Analog poly | 5 | **256** | All 256 factory programs, decoded from Oberheim's own SysEx. The SEM state-variable filter, whose state control morphs continuously from low pass through notch to high pass with band pass on a switch; through-zero FM between the oscillators; three independently mixable waveshapes each, hard sync, a square sub and white or pink noise; two OB-8-curve DADSR envelopes; a global LFO and a per-voice one; a 16-slot modulation matrix of 20 sources against 65 destinations; twelve effect algorithms; unison with stored chord memory |

That is thirteen synths and 4,309 patches. A fourteenth, the **Dream
Synth**, is built from the others: up to four of their sounds split and
layered across the keys, each layer with its own effects — see
[Dream Synth](live-performance.md#dream-synth--your-sounds-split-across-the-keys).

**See the sound.** Each oscillator page draws the wave it really makes and
names it — `saw+pulse 30%`, or `tri · not heard` when its level is down.
Envelopes, filters and LFOs have pictures too, on the synth's face (`v`) —
see [Device faces](automation.md#device-faces--see-the-sound-eight-knobs-at-a-time-v).

**With the mouse.** Drag a filter's corner: across for the cutoff, up for
the resonance. Drag an envelope's corners to set its times and levels.
Drag a B3's drawbars, or the Wavetable's picture to move the playing
frame. Every drag does what a key already does, is one `u`, and asks first
on a frozen track.

### The Juno-106

The Juno-106 sounds like a Juno-60 with a computer inside, because it is
one: a chip works out every envelope, LFO and filter move 236 times a
second. That gives it its snappy, slightly clicky attack and its stepped
sweeps. Add one from `Space` then small `a`, under **analog poly**.

- **HPF 0 is a bass boost**, not "off". Most factory patches use it. Set
  `hpf` to `1` for a flat sound.
- **Unison** is a hidden button combination on the real one. Here it is the
  third position of `assign`: all six voices on one note, and louder.
- **Portamento**: turn `porta` on and set `porta tm` for the glide speed.
- **Your keyboard's wheels** play the bender: the pitch wheel bends by
  `bend dco` (a whole tone to start with) and moves the filter by
  `bend vcf`; the mod wheel brings in vibrato at the `lfo mod` depth.
- **Changing patch keeps** `assign`, the portamento and the bender
  settings, as the real one does.
- **640 patches in 28 banks.** After the 128 factory patches (banks `A1`–`B8`)
  come 512 more in 12 banks by sound: `bass`, `lead`, `pad`, `strings`,
  `brass`, `keys`, `organ`, `pluck`, `bells`, `synth`, `arp/seq` and
  `perc/fx`. On the patch, `h`/`l` (or the left/right arrows) step inside
  the bank; `k` (or the up arrow) goes up to the bank row, where `h`/`l`
  or the arrows change bank on the same place, and so do `H`/`L`
  (`Shift`+left/right) on the patch.
- A few factory patches were made to be played a certain way — in unison,
  an octave up or down. The panel tells you; it never changes your
  settings for you.

The Juno-60 now answers your keyboard's wheels too: the pitch wheel bends a
whole tone and the mod wheel adds vibrato. On both Junos the wheel's vibrato
comes in at once, even while the LFO delay is holding the panel's vibrato
back, and a filter turned up until it sings now sings in tune.

### The B3 organ

A Hammond B-3 with its Leslie speaker. Add one from `Space` then small `a` (type
`organ`, or find it under **fm · keys**). Every key you play sounds; the
organ costs the same however many keys are down.

- **Drawbars** make the sound. Open the `[inst]` tab and press `]`: each
  page is a set of nine bars, 16' on the left to 1' on the right, hanging
  down like the real ones. `h`/`l` picks a bar, `j` pulls it out (louder),
  `k` pushes it in. Type nine digits to set a whole set the way organists
  write it: `888000000` is the classic jazz sound. You can click or drag a
  bar with the mouse too.
- **Two sets per manual**: the B set and the A# set. Set up two sounds and
  flip between them with `up set` on the SWITCHES page. `y` copies a set,
  `p` pastes it onto another.
- **The Leslie**: press `t` to switch between slow and fast, and listen to
  it speed up. `T` stops it. Your mod wheel does the same: push it past
  halfway for fast, pull it back for slow. Set `sus ped` to `leslie` if you
  want your sustain pedal to switch it instead.
- **Percussion** (`perc`) adds the plucked attack to the upper manual, on
  its B set. While it is on, the 1' bar is silent, as on the real organ.
- **Vibrato and chorus**: `vibrato` picks V1-V3 or C1-C3; `vib up` and
  `vib lo` choose which manual has it.
- **More than one keyboard?** `keys` set to `channels` plays the upper
  manual on MIDI channel 1, the lower on 2 and the pedals on 3. `split`
  splits one keyboard into pedals, lower and upper at the `split` and
  `ped spl` notes.
- **An expression pedal** on controller 11 swells the organ. Changing
  program keeps the Leslie's speed, the expression and how the keys are
  set up.

### The CS-80

The Yamaha CS-80 plays two synthesizers on every key, channel I and
channel II, and you play it with your hands as much as your fingers. Add
one from `Space` then small `a`, under **analog poly**.

- **Two synths per key.** `mix` balances channel I against channel II.
  Each channel has its own pages, `I VCO` to `I TOUCH` and the same for
  `II`. Press `o` to jump to the same control on the other channel, `y`
  to copy a whole channel and `p` to paste it onto the other one.
- **The ribbon bends from where you touch it.** On the face, drag along
  the ribbon above the keys: left bends down, right bends up, and letting
  go springs straight back. With `bend` on `RIBBON`, your pitch wheel bends
  the same way: about an octave up, much further down.
- **Press harder after the strike.** Each key has its own after touch:
  `aft br` brightens and `aft lv` swells that one note. A keyboard that
  sends key pressure plays it note by note; one that sends channel
  pressure presses every held note. With the mouse, hold a key on the face
  and drag up. The computer keyboard cannot send pressure.
- **How hard you strike** sets `init br` (brightness) and `init lv`
  (level), and `init bnd` starts a hard note flat and slides it up.
- **The patches**: bank A is the 22 factory sounds as the owner's manual
  pairs them (brass, strings, organ and more), read from its slider chart.
  Bank B is sixteen of Phosphor's own. Changing patch keeps your tune,
  volume, bend lever and drift.
- **742 patches in 20 banks.** After A and B come 715 more, in banks named
  for the sound: `charts` (more patches from panel charts), `brass`,
  `strings`, `pad 1`–`3`, `lead 1`–`3`, `bass 1`–`2`, `keys 1`–`2`,
  `pluck`, `perc`, `seq` and `fx 1`–`2`. On the patch, `h`/`l` step
  through the bank you are in. Press `k` to go up to the bank row
  (**bank brass of 20**): `h`/`l` there change the bank, and `j` comes
  back down. `H`/`L` on the patch change the bank too. The patch shows
  its place and a short name (`07 RichBrass`); the full name shows when
  you change bank and in the add list (`Space` then small `a`). Each bank starts with
  its easiest sounds and ends with its strangest. They are all level-matched, so stepping through is
  a fair listen. A song saved on any of them opens on it again.
- **Sustain** rings released notes on: mode `I` lets each one fade on its
  own; mode `II` rings the last ones until your next note cuts them.
- Eight voices. A ninth note takes the oldest (the original ignores it).

### The Wavetable

A wavetable is a row of waves. Each of the Wavetable's two oscillators
reads one, and `pos` moves along the row, so turning it — or letting an LFO
or an envelope turn it — morphs the sound from one wave to the next. Add
one from `Space` then small `a`, under **phosphor**. The picture above the knobs shows
the row with the wave you are hearing lit.

- **Pick a table**: `table` steps through 49 of them — basic shapes, analog
  filter sweeps, sync, phase distortion, FM, vowels, bells, breath, noise —
  all made by Phosphor's own formulas.
- **The patches**: a hundred, in ten banks — init, bass, lead, pad, pluck,
  keys, chord, seq, fx, texture. They all stand at about the same
  loudness, so stepping through is a fair listen. In every one the mod
  wheel does something and velocity reaches the level.
- **Move a knob with something else (modulation)**: on any knob press `a`,
  pick a source (an envelope, an LFO, a macro, velocity, the wheel…) with
  `j`/`k`, `Enter`, then `h`/`l` sets how far it moves the knob and `Enter`
  keeps it. Or go to the top of the panel, `k` onto the source chips, pick
  one up with `Enter`, walk to a knob and `Enter` again. A knob that moves
  shows `◆` and its reach in the source's colour. `A` lists what moves the
  knob: `Enter` holds a row to change it, `m` mutes, `d` removes, `y`/`p`
  copies. With the mouse, drag a chip onto a knob.
- **The four macros** come mapped: tone opens the filter, morph moves both
  tables, width spreads the unison, speed quickens LFO 1.
- **Draw an LFO**: on an LFO's page press `e`. `h`/`l` pick a point,
  `Enter` holds it, `h`/`l`/`j`/`k` move it, `,`/`.` bend the line after
  it, `a` adds a point, `d` deletes one. Or click and drag with the mouse.
- **Bring your own table**: on an oscillator's page press `i` and choose a
  `.wav`, a `.wt` or an `.mp3`. Wavetable files from other synths say how
  long their waves are; a file that doesn't asks you (2048 is usual). An
  MP3 can start a few points late (MP3 encoders pad the start), which
  shifts every wave a little, so use a WAV for tables when you have one. A
  long file shows its progress as it comes in; `Esc` stops it. The table
  knob then reads `USER:` and the name; turning it goes back to the factory
  tables, and `u` brings yours back. Choosing another patch drops your
  table too (`u` brings it back with the old patch). `w` writes the table
  to your library (the `wavetables` folder in Phosphor's folder) under a
  name you type, as a WAV other wavetable synths can read; a name another
  table already has is never written over — yours gets the next free one.
- **Edit a table**: on an oscillator's page press `e`. It opens on the
  wave you are hearing. `h`/`l` pick a wave, `Enter` holds it to draw:
  `h`/`l` walk across it carrying the level, `j`/`k` raise and lower it.
  `a` copies the wave, `d` deletes it (it asks), `y`/`p` copy and paste,
  `J`/`K` move it, `n` makes it full and centred, and `f` fills the copies
  after a wave with a smooth fade to the next one — draw a wave, add a few
  copies, draw the last, then `f` on the first. Or draw on it with the
  mouse. Every change undoes.
- **Your song keeps your tables**: they are saved beside it, so it opens
  the same anywhere. A table that can't be found keeps its place in red and
  plays the Basic Shapes table until you bring it back with `i`.

### Sampler

| Instrument | Type | Voices | Sounds | Description |
|-----------|------|--------|--------|-------------|
| **Sampler** | Sample playback | 64 | yours | 88 pads, one per piano key, eight sounds stacked on each with their own tune, trim, reverse and mute; per-pad trigger, poly, choke group, round robin, pitch, ADSR, level, pan, root and keytracking; a trim strip with a zero-crossing snap and a key that
hugs the sound; **keys mode**, where stretches of keys become chromatic zones playing one sound from a root; and resampling — record any instrument in the box onto a pad, free or cut to whole bars; and **chop** — cut a recording across the keys at its hits (kicks, snares or hats), on a beat grid, or into even slices |

64 is the number of voices allowed to sound at once, across the whole
instrument rather than per pad; the pool behind it holds 80, so a voice that
gets cut has somewhere to finish its fade. The per-pad limit is `poly`, which
runs 1–8 and counts *hits*.

---

### Patch Highlights

**DX7** (1,024 voices in 32 banks of 32): the eight original factory cartridges
— `ROM1A`, `ROM1B`, `ROM2A`, `ROM2B`, `ROM3A`, `ROM3B`, `ROM4A`, `ROM4B` —
followed by twenty-four themed banks (`EPIANO 1`, `EPIANO 2`, `BASS 1`,
`BASS 2`, `BRASS 1`, `BRASS 2`, `STRINGS`, `PADS 1`, `PADS 2`, `LEADS 1`,
`LEADS 2`, `ORGANS`, `BELLS 1`, `MALLETS`, `PLUCKS`, `PERCUSS`, `SYNTH 1`,
`PERCUSS2`, `ORCHESTR`, `FM MIX 1`, `PERC FX`, `FM MIX 2`, `TEXTURES`,
`ELECTRO`). Includes `E.PIANO 1`, `MARIMBA`, `SYN-LEAD 1`, `BASS    2`,
`BASS    1`, `TUB BELLS`, `BRASS   1`, `STRINGS 1`, `HARPSICH 1`, and the novelty
voices shipped alongside them (`TAKE OFF`, `WASP STING`, `..GOTCHA..`).
Pick a bank with the `bank` parameter, then a voice with `patch`;
stepping `patch` stays in the bank and `H`/`L` steps banks on the same voice
number (see [Programs and banks](controls.md#programs-and-banks)).


**Jupiter-8** (64 patches): the factory bank in Roland's own 8x8 numbering — `11 NEG SYNC`,
`13 JUICY FUNK`, `15 CARS SYNC`, `17 HAMMER LEAD`, `24 MELLOW RHODES`, `31 LO STRINGS`,
`45 PIPE ORGAN`, `51 TRAIN CHUG`, `57 TOMITA CHIME`, `63 KLINGONS`, `64 MUSIC OF THE SPHERES`,
`66 SOLAR WINDS`, `71 FAT FIFTHS`, `87 UPRIGHT BASS` and the rest. Names, numbers, voice modes
and character follow the original factory patch sheets; the parameter values are voiced to match
Roland's published description of each patch.


**Odyssey** (44 patches): Bass, Funk, Sync Lead, Bells, Pad, S&H, Zap, Hawkshaw Funk, Bennett Atmos, Numan Cars, Sci-Fi Wobble, Percussive Pluck, Thick Lead, Filter Sweep, Noise Hit, Duo Split, Snare Drum, Kick, Resonance, Squelch, Growl, Wind, Wah Bass, Stab, Buzz, Flute, Tremolo, Siren, Brass, Organ, Conga, Tom, Clap, PWM Bass, Violin, Oboe, Choir, Trombone, Marimba, Alarm, Robot, Whistler, Sitar, Theremin

**Juno-60** (56 factory patches, in the instrument's own seven banks of eight):

- **Bank 1** — 11 Strings 1, 12 Strings 2, 13 Strings 3, 14 Organ 1, 15 Organ 2, 16 Organ 3, 17 Brass, 18 Phase Brass
- **Bank 2** — 21 Piano 1, 22 Piano 2, 23 Celesta, 24 Mellow Piano, 25 Harpsichord 1, 26 Harpsichord 2, 27 Guitar, 28 Synthesizer Harp
- **Bank 3** — 31 Bass 1, 32 Bass 2, 33 Clavichord 1, 34 Clavichord 2, 35 Pizzicato Sound 1, 36 Pizzicato Sound 2, 37 Xylophone, 38 Glockenspeil
- **Bank 4** — 41 Violine, 42 Trumpet, 43 Horn, 44 Tuba, 45 Flute, 46 Clarinet, 47 Oboe, 48 English Horn
- **Bank 5** — 51 Funny Cat, 52 Wah Brass, 53 Phase Combination, 54 Reed 1, 55 Popcorn, 56 Reed 2, 57 Reed 3, 58 PWM Chorus
- **Bank 6** — 61 Synthesizer Organ, 62 Effect Sound 1, 63 Effect Sound 2, 64 Space Harp, 65 Funk, 66 Space Sound 1, 67 Mysterious Invention, 68 Space Sound 2
- **Bank 7** — 71 Percussive Sound 1, 72 Percussive Sound 2, 73 Whistle, 74 Effect Sound 3, 75 UFO, 76 Space Sound 3, 77 Surf, 78 Synthesizer Drum — the bank whose sound source is the VCF oscillating on its own

Names and spellings are Roland's, Glockenspeil included.

**B3 Organ** (28 programs, upper B set shown):

- **Players' sounds** — Jazz Trio 88 8000 000, Gospel Shout 88 8000 008, Blues 88 8800 000, Memphis Soul 88 8630 000, Onions 88 8800 000, Hard Rock 88 8000 000, Whiter Shade 80 0808 000, Soul Jazz 88 8110 000, Modern Jazz 88 8400 080, Gospel Comp 86 8600 006, Full Organ 88 8888 888, Ballad 00 8000 000, Theatre Tibia 80 0800 000, Bossa 80 0000 000, Prog Pad 33 6866 330, Bright Flutes 80 0008 888, Big Chords 84 8848 448, Groove 88 8804 664, Dark Rock 88 0000 000
- **The B-3's own preset keys**, each with the lower manual's preset of the same key — Stopped Flute, Dulciana, French Horn, Salicional, Flutes 8' & 4', Oboe Horn, Swell Diapason, Trumpet, Full Swell

**Juno-106** (128 factory patches, two groups of eight banks of eight):

- **A1** — A11 Brass, A12 Brass Swell, A13 Trumpet, A14 Flutes, A15 Moving Strings, A16 Brass & Strings, A17 Choir, A18 Piano I
- **A2** — A21 Organ I, A22 Organ II, A23 Combo Organ, A24 Calliope, A25 Donald Pluck, A26 Celeste, A27 Elect. Piano I, A28 Elect. Piano II
- **A3** — A31 Clock Chimes, A32 Steel Drums, A33 Xylophone, A34 Brass III, A35 Fanfare, A36 Strings III, A37 Pizzicato, A38 High Strings
- **A4** — A41 Bass Clarinet, A42 English Horn, A43 Brass Ensemble, A44 Guitar, A45 Koto, A46 Dark Pluck, A47 Funky I, A48 Synth Bass I
- **A5** — A51 Lead I, A52 Lead II, A53 Lead III, A54 Funky II, A55 Synth Bass II, A56 Funky III, A57 Thud Wah, A58 Going Up
- **A6** — A61 Piano II, A62 Clav., A63 Frontier Organ, A64 Snare Drum, A65 Tom Toms, A66 Timpani, A67 Shaker, A68 Synth Pad
- **A7** — A71 Sweep I, A72 Pluck Sweep, A73 Repeater, A74 Sweep II, A75 Pluck Bell, A76 Dark Synth Piano, A77 Sustainer, A78 Wah Release
- **A8** — A81 Gong, A82 Resonance Funk, A83 Drum Booms, A84 Dust Storm, A85 Rocket Men, A86 Hand Claps, A87 F X Sweep, A88 Caverns
- **B1** — B11 Strings, B12 Violin, B13 Chorus Vibes, B14 Organ 1, B15 Harpsichord 1, B16 Recorder, B17 Perc. Pluck, B18 Noise Sweep
- **B2** — B21 Space Chimes, B22 Nylon Guitar, B23 Orchestral Pad, B24 Bright Pluck, B25 Organ Bell, B26 Accordion, B27 FX Rise 1, B28 FX Rise 2
- **B3** — B31 Brass, B32 Helicopter, B33 Lute, B34 Chorus Funk, B35 Tomita, B36 FX Sweep 1, B37 Sharp Reed, B38 Bass Pluck
- **B4** — B41 Resonant Rise, B42 Harpsichord 2, B43 Dark Ensemble, B44 Contact Wah, B45 Noise Sweep 2, B46 Glassy Wah, B47 Phase Ensemble, B48 Chorused Bell
- **B5** — B51 Clav, B52 Organ 2, B53 Bassoon, B54 Auto Release Noise Sweep, B55 Brass Ensemble, B56 Ethereal, B57 Chorus Bell 2, B58 Blizzard
- **B6** — B61 E. Piano w/Tremolo, B62 Clarinet, B63 Thunder, B64 Reedy Organ, B65 Flute / Horn, B66 Toy Rhodes, B67 Surf's Up, B68 OW Bass
- **B7** — B71 Piccolo, B72 Melodic Taps, B73 Meow Brass, B74 Violin (high), B75 High Bells, B76 Rolling Wah, B77 Ping Bell, B78 Brassy Organ
- **B8** — B81 Low Dark Strings, B82 Piccolo Trumpet, B83 Cello, B84 High Strings, B85 Rocket Men, B86 Forbidden Planet, B87 Froggy, B88 Owgan

A48, A64, A65 and A66 were made for unison; A26 and A31 to be played an
octave up, A83 an octave down, and A81 as low chords.

**Little Phatty** (100 patches, ours rather than Moog's — the Stage II's factory
*names* are printed in its manual but no published source gives the parameter
values behind them, so the bank is original and named in our own voice, weighted
towards bass the way the real one is):

- **Moog bass** — Taurus Deep, Sub Anchor, Round Bass, Bass Pillar, Thumb Bass, Wood Bass, Rubber Bass, Octave Bass, Muted Bass, Fifth Bass, Tri Sub, Pulse Bass, Sine Floor, Dub Weight, Slide Bass, Sequence Lo, Fat Unison, Bass Bloom
- **Overload** — Growl Bass, Tarmac, Coal Face, Snarl, Fuzz Anchor, Grit Stack, Overdriven, Bark Bass, Diesel, Torn Paper, Anvil Bass, Bad Weather
- **Sync** — Sync Lead, Sync Scream, Sync Sweep, Hard Reset, Sync Bell, Sync Buzz, Sync Whistle, Sync Stab
- **Lead** — Solo Saw, Reed Lead, Glass Lead, Whistle Top, Portamento, Brass Lead, Ribbon Lead, Flute Solo, Nasal Lead, Octave Lead, Vox Lead, Cut Lead
- **Wave morph** — Morph Drift, Half Saw, Between, Wave Wash, Slow Morph, Pulse Width, PWM Strings, Thin Ice, Wave Chase, Shape Shift, Morph Bass, Tri To Saw
- **Sample and hold, and effects** — Random Steps, Sample Hold, Computer, Alarm, Siren, Radio Chirp, Wind Tunnel, Static, Bleep Bloop, Sonar
- **Slope** — 2 Pole Bass, 1 Pole Pad, Open Ladder, Leaky, Bright 12dB, 6dB Lead, Half Ladder, Slope Swap
- **Pluck and percussion** — Zap Pluck, Clav Pluck, Wood Block, Kick Drum, Tom Hit, Blip, Marimba, Snap Bass, Dry Tick, Bell Pluck
- **Drone** — Self Osc, Slow Swell, Held Tone, Deep Drone, Air Pad, Ghost Pad, Filter Wash, Long Fifth, Choir Mono, Night Hum

**Rhodes** (26 patches, by instrument rather than by factory number — a Rhodes
has no patch memory):

- **Mark I** — MK1 Stage, MK1 Bright, MK1 Mellow, MK1 Bark, MK1 Ballad, MK1 Funk, MK1 Bass
- **Suitcase** — SC Classic, SC Tremolo, SC SlowTrem, SC Deep, SC Warm, SC 88
- **Mark II** — MK2 Stage, MK2 Tight, MK2 Dark, MK2 Suitcase
- **Dyno** — Dyno, Dyno Bell, Dyno Ballad, Dyno Bright
- **Character** — Bell Tine, Hard Bark, Soft Silk, Woody, Growl Bass

**Prophet-6** (all 500 factory programs, decoded from Sequential's own SysEx
release rather than recreated, in the instrument's five banks of one hundred):
`Brassed Off`, `Thick Low Brass`, `Jupiter Bass`, `Old School House Org`,
`TwinCity Kitty`, `Slow S&H Pad`, `It's a Prophet...6!`, `Oberheim`,
`JarreHead`, `Saw Sync Lead`, `Vox Felicities`, `War of the Worlds`,
`Wub Acid`, `Circus Triangles`, `Prophet Six String`, `Mass Effect`,
`T8 Piano` and the rest — including the forty `P5` programs, Sequential's own
ports of the original Prophet-5 factory bank. Pick a bank with `bank`, a
program with `program` — stepping the program stays in its bank (see
[Programs and banks](controls.md#programs-and-banks)).

**TEO-5** (all 256 factory programs, decoded from Oberheim's own SysEx release
rather than recreated, in the instrument's sixteen banks of sixteen):
`It's an Oberheim`, `Sync Growl`, `Weeping Wah`, `Bandpass Arp`,
`Bouncy Min9`, `Quintuple Mono`, `OB-X  S & H`, `OB-8 SoftSweep`,
`Ring Laboratory`, `Super Notch`, `Carillon`, `Phat Boi`, `2001 Choir`,
`Lofi Pad`, `Fields Pad` and the rest, each filed under the category the
instrument files it under — pad, lead, bass, poly, keys, string, pluck, bell,
arp, brass, voice, organ, perc, tuned perc, sfx. Pick a bank with `bank`, a
program with `program` — stepping the program stays in its bank (see
[Programs and banks](controls.md#programs-and-banks)).

---

## Plugins — CLAP and VST3

Phosphor plays the CLAP and VST3 instruments and effects you already have.

**Add one.** For an instrument, press `Space` then small `a` and open the **Plugins**
family. For an effect, open a track's effects browser (`a` in `[trk fx]`)
and `l` on its Plugins section. The first time, Phosphor scans for plugins and shows
its progress; `Esc` stops it. In the add browser `/` narrows the list; in
the effects browser's plugin list, type to narrow it. `j`/`k` (or the arrow keys) move,
`Enter` picks. The ones you used last sit at the top.

**Where it looks.** The usual folders for your system — on a Mac
`~/Library/Audio/Plug-Ins/CLAP` and `…/VST3` and the same under `/Library`;
on Linux `~/.clap`, `~/.vst3`, `/usr/lib/clap` and `/usr/lib/vst3`; on
Windows the Common Files `CLAP` and `VST3` folders — plus every folder in
`CLAP_PATH`. Installed something new? Pick **rescan** at the bottom of
the list — it counts the list's own kind, `1 instrument · 2 skipped` — or
press `s` on the audio setup card (`Space+g`). A file that will not load is
listed under the rescan row with the reason, and is tried again on the next
scan.

**Play it.** A plugin's controls are an ordinary Phosphor panel: `j`/`k`
pick one, `h`/`l` turn it (`H`/`L` stride on an effect's), `Enter` holds
it, `u` undoes, and `M` teaches it to a knob on your controller — on an instrument or an
effect, and the knob keeps its control even if an update reorders the
plugin's. Values read the way the plugin writes them ("-6.0 dB", "Saw").
On a long panel, `/` finds a control as you type its name: the arrows go
to the next match, `Enter` keeps it, `Esc` goes back. Controls a plugin
keeps hidden or read-only are left out. `Space` then small `w` (or `w` on the panel)
keeps presets of the panel and the plugin's own state, a bank for each plugin;
loading one builds the plugin again from that state. Plugin windows do not open — the panel is
the plugin. What a plugin prints for its makers never draws over the
screen: it goes to `phosphor_debug.log` when Phosphor runs with
`PHOSPHOR_DEBUG=1`, and nowhere otherwise (macOS and Linux).

**Latency.** Some plugins delay their sound — a look-ahead limiter, a
linear-phase EQ. One that does says so ("1.5 ms delay") when you add it
and beside its name in its panel, and Phosphor holds every other track and
bus back to match, always, so the mix stays in time. Exports start on the
song's first sample all the same, and the metronome is held back with the
music. The audio setup card (`Space+g`) shows how late the whole mix is
heard, and recordings — audio and MIDI — are placed with that in mind. The
track you are playing live (the armed one your keyboard plays, or an armed
audio track you are monitoring) skips the hold-back while the transport is
stopped or recording, so it stays playable; during playback every track
stays in time. The count-in's click waits for the plugin delay too. A
bypassed plugin is out of the path, and out of the reckoning. Two things
are not compensated yet: a sidechain key, and the sends of a track in a
group whose own effects add delay.

**Saved with the song.** The song keeps each plugin's own state, so it opens
sounding the same, and an export builds its plugins fresh from that state.
If a plugin is not installed when you open a song, its slot keeps its place,
red and silent, until it is back — nothing is lost.

**When one crashes.** Scanning tries each file on its own, so a plugin that
crashes there is skipped, not Phosphor. Before a plugin loads into a song
with unsaved changes, a [saved version](saving-and-undo.md#saved-versions--spaceu) is kept,
named `before <plugin>`. If a plugin takes Phosphor down while loading, the
next start offers to open that version, then asks before loading the plugin
again; one that crashes twice is skipped until you rescan. A plugin that
loads cleanly afterwards is forgiven.

---

See also: [The drum rack and the sampler](sampler-and-drums.md) · [Presets and the library](sounds.md) · [Mixing and effects](mixing-and-effects.md)
