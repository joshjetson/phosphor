# Changelog

What changed, newest first. The application reads this file to show a "what's
new" card the first time you run a version you have not seen. Each section is a
`## X.Y.Z — Title` header, a blank line, and a short prose summary — the same
words as the release notes, without the install line, which the app supplies.

## 0.3.203 — Fix a vocal note by note

Press Enter on a recorded vocal's clip panel and its notes appear on the piano roll's key grid, the pitch as sung drawn faint through them and the pitch they'll sing at now drawn bright, with your chord track lighting the rows. Pick notes with h and l, move them a semitone with j and k (finer steps down to five cents), or let f land every move on the song's notes. Q opens a card that pulls the whole take toward your chords or key by an amount you set while you listen. ~ flattens a vibrato, o keeps the voice's character on big moves, t cuts a note and g joins two, y and p copy a note's treatment, Backspace puts a note back as sung. Click a note to pick it and drag it up or down. The recording itself is never changed: the clip plays a corrected copy, a ≈ marks a clip with moved notes, exports always use the corrected copy, and every edit undoes. A take of chords can be moved as a whole.

Also: the test suite runs in about a third of the time, and the README and guides are up to date with everything since 0.3.186, including how to get the optional window.

## 0.3.202 — Tune plays your notes

Tune can now follow notes you play instead of the key: its new from row takes them from the keyboard — a controller or the computer keyboard, even with a vocal track selected — or from any instrument track, such as the lead synth playing the melody. The voice snaps to whichever held note is nearest the moment it starts, reaching up to six semitones, with a short grace after you let go so a legato line doesn't drop out. When nothing is held, rest decides whether the voice passes through untouched or goes back to the song's key and chords. Held notes light up on the note strip. r learns the scale from what you play, and a click on a note of the strip cycles it. Following a lead synth in a test song, the voice landed on the played note 95% of the time with Natural and 99% with Robot.

## 0.3.201 — Tune, and drag anything that looks draggable

Tune is a new auto-tune effect, in the effects browser under Pitch & voice. It follows your song with no setup — the chord track first, then the song's key, then every note — and pulls each sung note to the right one within a couple of cents while you sing through it live (its delay is a few milliseconds and the other tracks stay lined up). Speed sets how hard it snaps: at zero you get the hard, stepped robot sound, with the warble on or off as you choose; Natural keeps your vibrato and scoops. Flex, human, vibrato, a reference A and a note strip (each note followed, left free, or left out — n reaches it) shape it, and eight sounds start you off (w). Its face shows your pitch as a live curve against the lit notes. Breaths and consonants pass through untouched, and a chord played into it passes through with a word saying it follows one voice.

Anything that looks draggable now drags: an EQ band's dot (across for frequency, up for gain, the wheel for Q once picked, double-click to switch it on or off) and every number in its readout; a synth's filter corner (cutoff across, resonance up) and envelope corners; drawbars; the compressor's knee, the gate's threshold, the delay's first repeat and the small pictures of the other effects; fades (up and down for shape), a clip's gain tag, automation lines (bend a segment; 0 straightens it), tempo, signature, chord and section marks on the ruler, sample zone ends, chop settings, the wavetable's frame and more. Rows in setup, the MIDI map, the progression editor, the Dream Synth and the sampler lists click. Every drag is one undo step, asks before changing a frozen track, and does what a key already does. The right-click menus list exactly what the keys can do there, with the key beside each, and there are new menus on effect slots and controls, EQ bands, instrument controls and automation lanes. Double-clicking a track's level, pan or send resets it, as in the mixer. The wheel over the bar numbers zooms the arrangement.

Fixed: keys and clicks in the practice room no longer reach the song behind it, and double-clicking a loop-launch circle no longer launches it twice.

## 0.3.200 — Join clips, and loop a sixteenth

Join clips: select two or more clips on one track and press g, or right-click and choose join clips — on a held clip, g joins the next one, so g g g keeps going. Clips of notes join at once with every note where it played; recordings are rendered into one new recording of exactly what played, with a progress line and Esc to cancel.

Loop a small part: drag the loop's ends on the bar numbers and they snap to the grid you can see — zoom in and the loop goes down to a sixteenth, or a thirty-second. Drag on an empty part of the bar numbers to draw a new loop; double-click the loop to turn it on or off; click a bar number to move the playhead there. Right-click the loop to copy, cut, paste, paste layered or duplicate everything in it across every track — stamp a sixteenth of drums a few times at the end of bar 8 and you have a fill. Pasting ends held notes only on the tracks it lays notes on, so a pad ringing through a fill keeps ringing; a copied loop cuts notes at its end, while whole sections moved on the sections row keep their ringing notes.

Fixed: on a short loop, the notes at the start of the loop played up to one audio buffer late — an audible flam on a sixteenth loop. The loop now wraps exactly on time at any tempo and buffer size. Dream Synth layer panels keep showing live signal when the track's instrument is swapped.

## 0.3.199 — See the sound go through an effect

Open an effect while the song plays and you can see what it does: every effect has in and out meters, and the EQ and the filter show the live spectrum behind their curve — what goes in, dim, and what comes out, bright — so a boost or a cut is something you watch happen. The saturator shows a dot riding its curve; the compressor, limiter and gate keep their gain-reduction history. It works on tracks, returns, the master, Dream Synth layers and the loop-launch screen. i steps it between in and out, out alone, and off. Only the effect you have open is measured, and the sound is exactly the same with it on.

The EQ's first band — a high-pass that starts switched off — now answers: turning any part of an off band switches it on, o switches a band on or off, an off band is drawn on the curve as a hollow ring, and a high-pass says plainly that it has no gain rather than doing nothing. A fresh EQ still changes nothing until you touch it.

In the window, the piano roll's live lanes are a glowing 3D road while the song plays: notes shaded round like rods, a beam of light rising up each lane while its note sounds, a flare as each note lands, and a playhead with a white-hot core.

## 0.3.198 — The window glows

The optional window (phosphor --gui) now glows like a phosphor screen: notes, curves, waveforms, knob arcs, meters and coloured words give off a soft neon light in their own colour while the background stays dark and the letters stay sharp. Whatever you're changing glows brightest — the knob you're turning, the notes under the cursor, the playhead. The transport lights up too: the bar·beat counter as a dot-matrix display, the beat lamps flaring on each beat, PLAY in green and REC in red, pulsing with the beat. Cmd+G (Ctrl+Shift+G on Windows and Linux) steps the glow between full, soft and off; light themes get only a faint ink bleed.

Also new: each oscillator page shows the oscillator's real wave — "saw+pulse 30%", "tri · not heard" — in the window and, as a braille picture, in the terminal; sparks are soft embers with trails; the DX7's tile shows its carrier envelopes; the CS-80's ribbon and keys, the vocoder's bands, the pitch shifter, the time processor and the limiter have pictures; the envelope's moving dot follows keys you play live as well; and a Mac set to Reduce Motion opens the window with motion off.

## 0.3.197 — The window's synth faces come alive

In the optional window (phosphor --gui), the synth and effect faces are drawn properly now: envelopes as shaded curves with handles, the stage you're on lit and a dot riding the newest note's envelope while the song plays; filters as their real response curve, a Juno's or CS-80's high-pass and low-pass as one; smooth LFO waves; the DX7's algorithm as operator keys with its feedback loop; wavetable frames stacked in depth; the compressor's curve with the live input and gain reduction; the EQ's curve; delay repeats, tape loops and reverb decays; knobs with faces, drawbars you can see pulled, and panels with a little depth. Motion is on in the window by default — sparks as soft lights, sounding notes lit from inside, the playing clip pulsing on the beat — and it keeps its own setting (Space then * in the window), separate from the terminal's. In the terminal, the envelope's moving dot now shows too while playing with motion on; nothing else there changes.

## 0.3.196 — Song tools on the command line

Four tools that work on a song without opening Phosphor — handy over SSH or on a Raspberry Pi, and they never change the song. phosphor --stems song.phos writes one WAV per track and return plus the master, all starting at bar 1 and the same length; the tracks and returns add up to the mix. phosphor --loudness song.phos (or a WAV or MP3) gives integrated loudness, short-term maximum, true peak and loudness range, and says what Spotify, Apple Music, YouTube and Tidal will do to it. phosphor --diff a.phos b.phos says what changed between two saves, track by track, and --versions lists the versions Phosphor kept so you can compare against one. phosphor --info song.phos lists every track with its instrument and patch, and any sample or plugin that's missing. Each has --json for scripts.

## 0.3.195 — Pattern lanes, and Phosphor's icon

Type a rhythm and it plays. On a drum or instrument track, " opens a pattern field: write bd*2 [~ sn] hh*8, or c3 e3 g3 <b3 a3> on a synth, in the mini-notation TidalCycles and Strudel use, and Enter makes a looping clip from it. Change the text while the song plays and the new pattern comes in on the next bar. A mistake is shown in plain words at its column and nothing changes until it's right; c in the piano roll prints the pattern into ordinary notes you can edit. Rests, groups, one-per-bar alternation, speed-ups and slow-downs, repeats, holds, random drops that are the same every play, chords, a kit's second kick or snare, and Euclidean rhythms that match Strudel's exactly are all in; a pattern pasted from Strudel as s("…") works as it is.

The window version now shows Phosphor's icon: in the Dock and the app switcher on a Mac, on the program, the taskbar and Alt+Tab on Windows, and on the window on Linux, with a desktop file to add it to the menus. On a Mac, assets/macos/make-app.sh makes a Phosphor app for your Applications folder that opens the window version, so it can live in the Dock.

## 0.3.194 — Follow a drum machine's clock

Phosphor can now play in time with your gear. On the MIDI tab of Space+G, f picks the input that sends clock — a drum machine, a hardware sequencer or another program — and Phosphor follows its tempo, start, stop, continue and song position; the top bar reads ext:121.4. Its tempo settles in a second or two and stays within about a millisecond of the master for as long as you play, through jittery USB and Bluetooth timing. Your own stop sits Phosphor out while the master keeps running, and play brings it back in on the next bar; R arms recording for the master's start. If the cable comes out, the bar says lost and Phosphor keeps playing at that tempo until it's back. [ and ] set a small delay to match your cable, F goes back to Phosphor's own tempo, and when you do, Phosphor offers to keep the master's tempo for the song.

Fixed: an audio clip no longer jumps when the tempo changes while following a clock.

## 0.3.193 — Effect presets, and Dream layers with their own effects

Save any built-in effect's settings as a preset and use it on any track in any song, the way synth presets work: w on the effect opens its presets, W saves, * stars. Every effect comes with factory presets to start from — big hall, plate and spring reverbs, slapback, dotted-eighth and dub delays, low cut and vocal presence EQs, reel-to-reel and cassette tape, mono and wide utilities, and more. In the effects browser, w on an effect shows its presets so "reverb · big hall" goes on in one step, and the library and favourites list them too.

Dream Synth layers now have their own effects (up to three) and sends to the song's returns, so one hand can be wet while the other stays dry; their sends stay in time with the dry sound even when the song holds tracks back for a pitch shifter. A layer can hold its notes, so a pad keeps sounding while the other hand plays — Enter on hld, 1–4 on the stage view, or a MIDI button you learn. Dream patches can be starred. And undoing the delete of a patch whose bank was removed elsewhere now brings the bank back with it.

Your favourites stay readable by older versions of Phosphor: the newer kinds of favourite live in their own file beside the old one.

## 0.3.192 — The engine rests when it's silent

Instruments and effects with nothing to play no longer do any work. A synth-heavy song sitting stopped now costs about a third of what it did — one busy test song went from a whole core to a sixth of one — and quiet stretches inside a song get cheaper too, which matters most on a Raspberry Pi. Nothing sounds different, to the bit: a note after a rest plays exactly as before, reverb and delay tails ring out fully before they rest, and things that make sound on their own (tape hiss, a delay fed past 100%, a self-oscillating filter) never rest.

Fixed: a Dream patch with a Wavetable layer could build up sound on its right channel (since 0.3.185).

## 0.3.191 — The window draws in full resolution

In the optional window (`phosphor --gui`), the parts that gain most from real pixels are now drawn at full resolution: waveforms on audio clips, in the takes panel, the sampler and the chop screen; notes on MIDI clips; the piano roll with rounded notes shaded by velocity, crisp grid lines, a playhead that glides, the velocity lane and the overview strip; smooth meters with exact peak marks; fader caps at their exact value; and every knob as a smooth arc. The layout, keys and clicks are exactly the same, and the terminal version is unchanged, character for character.

## 0.3.190 — Quiet when nothing is moving

Phosphor now redraws the screen only when something on it can change. Sitting still — a song open, nothing playing — it used to rebuild the screen about sixty times a second; now it rests, using well under 1% of a core instead of 7–12%, and writes almost nothing to the terminal. That means longer laptop battery and more room on a Raspberry Pi. Nothing looks different: playing still draws every frame, meters still fall away when you stop, an armed track's input meter still jumps the moment you make a sound, and keys answer as fast as before. The window version rests the same way.

## 0.3.189 — An optional window

The terminal is still Phosphor's home. For anyone who would rather have a window, `phosphor --gui` now opens the same Phosphor — every screen, every key — in a window of its own: crisp fonts, waveforms and meters drawn without gaps between characters, right-click that just works, files dropped straight onto it, and Cmd+= / Cmd+- for the text size. Closing it, or quitting from the Dock, asks about unsaved changes as quitting always does, and logging out keeps your song as a saved version. The Windows download includes it; on a Mac or Linux, install with `cargo install phosphor-studio --locked --features gui`. Builds for the Raspberry Pi leave it out entirely, and plain `phosphor` is exactly as before.

## 0.3.188 — Auto chop, and a tidier effects browser

Press C on any clip to chop it across a sampler's keys automatically. A card asks how first — by the hits it hears (kicks, snares, chord changes), into equal slices, or on the beat — shows where the cuts will fall, and c lands it. An audio clip (a browser recording or an imported loop) lands on a new sampler track with a replay clip that plays the slices in the original rhythm, so the song sounds the same and you can rearrange the chops by moving notes; the chopped clip comes off its track and the new track gets the same effects, sends, fader and pan. A clip of notes — chords you played on a synth — is played through its instrument first and cut where each chord was heard, swing included; a chord played twice shares one key. Inside a sampler or drum rack, C picks a file and chops it onto the keys or pads. One u takes it all back.

The effects menu is now a browser like the add-instrument one: sections (EQ & filter, dynamics, drive, space & time, pitch, MIDI effects, audio processing, plugins), recent picks and favourites, / to search and * to star. Effects that can't go on a track show greyed with the reason.

## 0.3.187 — Right-click in iTerm2

If right-clicking did nothing in iTerm2, iTerm2 was keeping the click for its own menu — it does that until you tick one setting. Phosphor now notices and, on the first click of a session, tells you where: iTerm2 → Settings → Pointer → "Right click reported to apps, does not open menu" (it works at once, two-finger clicks included). ? always opens the same menu from the keys. On a Mac, Ctrl+click now counts as a right-click too, and the help and the troubleshooting guide explain all of it.

## 0.3.186 — Sample from your browser, and guides that are easy to find

Record what your computer plays straight onto a track. On an audio track, Enter on the input cell steps to sys — the computer's own sound — and on a Mac o picks one app, such as Chrome or Safari, or all of it. Press R, play a video or a song in the browser, press R again, and the take is on the track; C on the clip chops it onto a sampler. On a Mac, Phosphor asks once before macOS asks for its Screen Recording permission, and tells you where to allow it. On Windows it records everything the speakers play.

The README is now a short page — what Phosphor is, how to get it, and a five-minute first beat — and everything else lives in guides under docs/, one per topic, from instruments and recording to live performance and every key A to Z. Nothing was cut; a few wrong keys and old counts were put right on the way. New players get a short tour on their first launch, and Space then h offers it again any time.

A correction: the quantize card opens with Space then small q (the notes for 0.3.182 said capital Q).

## 0.3.185 — The Dream Synth

A synth you build from the others. Add Dream Synth from the add list (last under Synths) and make banks of your own, named as you like. Each patch is up to four layers, and each layer is any sound from any synth in Phosphor — or one of your hardware synths over MIDI — with its own key range, octave, velocity range, volume and pan. Put a bass in the left hand and brass in the right, stack two synths into one pad, or play a rack of hardware from one keyboard. r learns a zone from the keys you play.

Your Dream banks live on this computer and are the same in every song; each song also keeps its own copy, so it plays as you left it, and if you've changed the patch since it says so and U takes the new one. For the stage: your controller's program change picks a patch, two learnable buttons step through your set, and v opens a stage view with the patch name large and every zone labelled. Switching patches lets the last ones ring out, and a layer with nothing to play costs nothing.

## 0.3.184 — The library: find any sound

Space then capital L opens the library: one search over every sound in Phosphor — every synth's patches, drum kits, the sampler, effect sounds, your presets and your own kits. Type and it narrows as you go, forgiving a typo ("brsas" finds the brasses), putting exact names first and lifting your favourites and the track's own synth. Tab narrows to synths, drums, effects, your sounds or your stars; Enter loads a sound onto the track (or adds a track for another instrument) and an effect sound onto its effect; * stars. A frozen track asks before it changes.

Also: Ctrl+J and Ctrl+K now move in lists as the help always said — Ctrl+K used to be taken by the computer keyboard everywhere.

## 0.3.183 — Your sounds in every song: presets and favourites

Save any sound you've tweaked and use it in every song on this computer. On any instrument's panel — every synth, the drum machines, the sampler and plugins — w opens your presets and W saves the sound (it asks before saving over one). A plugin preset now keeps the plugin's whole state. While a preset plays, the patch reads "user: <name>", and the song remembers it. There's no longer a limit of 128 per instrument.

Star any sound with * — a factory patch, a library patch or your own preset — and Space then capital F lists every star, grouped by instrument. Enter loads it on the track (or adds a track with that instrument), and the list stays open so you can try the next. Favourites are kept by name, so they survive new banks being added.

## 0.3.182 — Swing, groove and note tools

Quantize the way you want it: Q quantizes the notes in reach, and Space then small q opens its card — grid (with triplets), strength, MPC-style swing and note ends — moving the notes as you turn it, so you hear it before you keep it. Every note remembers where you actually played it, so you can quantize softer later or get your take back. Each clip can swing (; opens its groove: swing on 1/16 or 1/8 and a push of up to 30 ms either way), and it plays swung in exports and freezes too, bar by bar even through odd meters.

Note tools on a selection: { } move notes by an octave, F fits them to the scale, D or Ctrl+D duplicates (Ctrl+D used to delete), E makes them legato, t chops them, and ? opens a menu of strum, humanize, velocity, invert, reverse, overlaps and select-by. Every tool is one u.

## 0.3.181 — 512 more Juno-106 patches

The Juno-106 grows from 128 patches to 640: after its sixteen factory banks come twelve banks by sound — bass, lead, pad, strings, brass, keys, organ, pluck, bells, synth, arp/seq and perc/fx. On the patch knob h and l step through a bank and H and L change bank; every patch shows its own name, and old songs open on the same patches they always had.

## 0.3.180 — 768 more DX7 voices and 500 more Prophet-6 programs

The DX7 grows from 256 voices to 1,024: after the eight factory cartridges come twenty-four themed banks of 32 — electric pianos, basses, brass, strings, pads, leads, organs, bells, mallets, plucks, percussion, orchestra, textures and electro. The Prophet-6 grows from 500 programs to 1,000: after its five factory banks come leads and bass, motion pads, bass and pluck, brass and pads, and motion and fx. On either, h and l step through a bank and H and L change bank; old songs open on the same sounds they always had.

## 0.3.179 — The computer keyboard speaks your layout

Playing notes on the computer keyboard (Ctrl+K) now works on keyboards from other countries with nothing to set up. Phosphor asks macOS or Windows what each key types, so a French (AZERTY), German (QWERTZ), Spanish, Dvorak or Colemak keyboard plays the notes in the same piano shape QWERTY does. Changing your input source is picked up the next time you press Ctrl+K. A layout you taught Phosphor yourself still comes first, and on Linux or over SSH it stays QWERTY until you teach it one. Thanks to Samuel Souk Aloun for this one.

## 0.3.178 — 742 CS-80 patches

The CS-80 grows from 27 patches to 742, in 20 banks. Banks A and B are as they were; after them come banks named for the sound — charts, brass, strings, pads, leads, basses, keys, plucks, percussion, sequences and effects — each running from the plainest sounds to the strangest. On the patch knob h and l step through the bank, H and L change bank (or k up to the bank row), and every patch shows its own name. All of them are level-matched, clean and distinct, and songs keep the patch you chose.

## 0.3.177 — Choose your input and output

The audio card (Space+G) now lets you pick your sound card. Move to input or output with j and k and press Enter: a list of your devices opens — the Mac's own default first, then each device with its inputs and rate — and Enter picks one. A new input takes over at once, with armed tracks and monitoring carrying on; an output switches at once when it runs at the same rate, or from the next start when it doesn't. If an input runs at another rate from the output, it says so and offers to use one device for both. Your choice is kept for this computer, and if that device is unplugged or busy at the next start, the Mac's default stands in and the card says so in red. An interface with four inputs offers all of them on a track: in1, in2, 1+2, in3, in4 and 3+4. phosphor --list-devices prints them all.

## 0.3.176 — Comping and punch-in

Punch: the loop brace is the punch range. Turn on the punch cell beside rec (or Space then |), pick 0, 1 or 2 bars of pre-roll, and R starts the song before the brace and records only inside it. Audio punches cross smoothly into the take underneath at both edges, which is kept, and you hear the old take right up to the brace; MIDI punches merge or replace only the notes inside.

Comping: loop-record a few passes, hold the clip and press e to see every take on its own row. Swipe across a take — with the keys or the mouse — and that take plays for that stretch, with a smooth crossfade at every switch; t puts a take over the brace, w takes it whole, s lets you hear one alone. c prints the comp as a new take in the background (Esc cancels). Every take is kept until you delete it, and your own razor cuts stay where you made them.

A take now replaces only the bars it was recorded on, so stopping part-way through a pass no longer silences the rest of the bar.

## 0.3.175 — Fixes from a second round of full songs

- A frozen track keyed off another (a vocoder's voice, a ducking compressor's kick) goes out of date — red, playing live — when that key track changes, so it never plays stale words or ducking.
- j and k move between tracks in select mode instead of doing nothing.
- A bounce sounds exactly like playback, even for synths that drift and wander.
- An external synth's fader and pan send its volume and pan (CC7 and CC10, gently paced), and its sends, EQ and audio effects say why they don't apply.
- A crossfade never claims more length than it can play; fade lengths read in beats and seconds.
- Saying yes to "unfreeze it to edit?" carries on with the key you pressed, where you pressed it.
- Deleting a track another effect keys off asks first and says which effect loses its key.
- Save As takes the song's recordings and imports along; a new song's first save starts in the songs folder; F freezes from any cell; stems skip external synths.

## 0.3.174 — Filter, saturator, gate and utility

Four everyday effects, each built to sound right rather than just work:
- **filter** — low-pass, high-pass, band-pass, notch and peak at 12 or 24 dB, and a ladder; resonance that rings in tune up to self-oscillation without running away; drive; an LFO free or locked to the song; an envelope that can follow another track. Sweeps don't zipper, and added on its own it changes nothing.
- **saturator** — tape, tube, transistor, fuzz and fold, plus a bit and rate crush: clean of the harsh fold-back cheap distortion makes, with automatic gain that keeps it as loud as what went in, so more drive never just means louder.
- **gate** — threshold with a return, hold, range, duck, a key filter, listen, and lookahead that keeps the track in time; it can open a snare roll off the kick.
- **utility** — gain, pan with a choice of law, width from mono to 200%, mono bass, channel swap, phase flip and a DC filter; at its defaults it passes your sound through bit for bit.

Also: one bad sample from a plugin or a runaway synth no longer silences the whole mix through the filter, saturator, utility, vintage sampler or delay; and the saturator and vintage sampler now report their tiny delay, so a dry copy alongside lines up (old songs with a vintage sampler hold their other tracks back by 8 samples to match).

## 0.3.173 — The vocoder, and playing your hardware synths

A vocoder that makes a synth talk. Add vocoder to a synth track and say yes to "add a voice track on input 1?": a mic track is made for you, muted so the speakers don't feed back (use headphones), and the synth's notes become your voice — play keys and sing. On a mic's own track it speaks with no keys at all: a whisper, a robot on one note, or a robot that follows your pitch. Twenty bands that follow fast without the usual buzz, the s and t sounds passed through so words stay clear, formant shift, hold to freeze a sound (f), and fifteen sounds. Every effect now has its own sidechain source, so a compressor ducking to the kick can sit right after the vocoder on the same track; old songs sound exactly as they did.

External synths: add one from Space then small a → Tracks, pick its port and channel on the [inst] tab, and the track's clips, keys, arps, chords and controller lanes play your hardware, with a latency setting to line it up. Stopping, muting, changing port, unplugging and quitting never leave a note hanging. MIDI clock out (Space+G, then the MIDI tab) keeps drum machines and sequencers in time, follows tempo changes, and moves them to the right place when the song loops or jumps. A synth that isn't plugged in shows red and reconnects by itself.

## 0.3.172 — Fades and crossfades

Audio clips fade in and out. Hold an audio clip with Enter and press f: h/l set the fade-in, H/L the fade-out, j/k pick the shape (linear, equal power, log, exp or S-curve), Backspace clears one, and the whole visit is one u. F fades to the playhead from the nearer end. Where two clips meet, x makes a crossfade on the seam — equal power keeps two different sounds level, linear or S-curve suits one recording cut in two. With the mouse, a held clip shows fade handles at its top corners and a fade shows its handle where it ends. Fades move, copy and undo with their clip, and a razor cut inside a fade or a crossfade changes nothing you hear. Clips without fades keep the short anti-click edge they always had, so old songs play exactly as before.

Also: pressing a long clip no longer scrolls the lanes away from under the mouse mid-drag.

## 0.3.171 — Stems, and bounce in place

Export stems: in the export panel (Space then small b) set files to stems, and every track you can hear gets its own WAV — each group as one file, each return something sends to, and Master.wav with the whole mix — all starting on the same frame and the same length, so they line up in any DAW. They land in a new folder each time, never over an old one, and Esc leaves nothing behind. Stems are taken after each track's own effects and fader, without the master's chain (Master.wav has it).

Bounce in place: b on the tracks pane turns a track into audio on a new track right below it, taking over its fader, pan, sends, EQ and automation; the original is muted, not removed. On picked clips only those clips are bounced. B asks, then replaces the track with its audio. One u brings everything back. Also: a file dropped on Phosphor on Windows now imports.

## 0.3.170 — Bring in your audio

Drop a WAV or an MP3 on the window, or press Space then small i (or I on the tracks pane), and it lands on an audio track at the playhead: on the audio track under the cursor if there's room, or on a new track named after the file. It never covers a clip that's already there. A file at another sample rate is converted once with a clean, high-quality converter, long files come in on their own with a progress line while the song keeps playing (Esc stops it and leaves nothing behind), and the song keeps its own copy, so your original file is never touched. A drum loop that is clearly a loop comes in synced to the song; a vocal or a pad plays as it is (w syncs it later). The whole import is one u. A WAV that was cut short or written as a stream brings in what's there and says so, and a recording cut short by a crash now opens and says so instead of going missing.

## 0.3.169 — Quieter on the CPU, cleaner synths, and fixes from full songs

An idle Phosphor no longer burns your computer: a song sitting stopped used two to three whole processor cores, and now uses about a tenth of one — cooler, quieter fans and longer battery, and far better on a Raspberry Pi. Busy songs are as quick as before and use about a third less processor.

Every synth now has a coupling on its output that removes a constant offset some patches carried (791 notes across the banks, the DX7 worst) — it takes nothing you can hear off even a 30 Hz sub.

Fixes found by making whole songs:
- Space+O starts on the song itself and lists its older saves last, and going back to one asks plainly first, so a habit of Enter, Enter can't land you in an old version.
- Typing a send value and moving on keeps what you typed.
- The track you picked with Enter records, wherever the cursor wanders; the bar says which track records when it isn't the one under the cursor.
- A compressor keyed by another track no longer adds automatic makeup gain (up to 10 dB) — songs saved before keep the makeup they had, so they sound as you left them.
- Unfreezing gives back the record arm; the tracks pane fills the room when the clip view closes; clip numbers stay in order after a section swap; zoomed-out ruler numbers no longer run together; new tracks start at exactly −2 dB.

## 0.3.168 — Wingman

Laying a bass line or a melody over chords you played earlier? Add wingman to the track you're playing (fx menu, MIDI) and pick the chord track it follows: as the song plays, the chord's keys light up beside your piano roll in their own colour, the chord's name shows with the next one a beat ahead ("Cm7 → F9"), and the keys you press that the chords are playing get a mark — a dot for the same key, a ring for the same note in another octave. It lights what you hear, not just what was written: a pitch shifter on the chord track, its automation and LFOs, the chord devices and the instrument's own octave or transpose all count, and an arpeggiated chord still shows the chord. Enter or a click on its source row picks the track from a list.

Also: the recording take counter counts again, the effects menu fits the smallest screen, the live note lanes show on a track with no clip yet, a clip move says where the clip went, and Enter after typing a clip number jumps to it.

## 0.3.167 — Record your knob moves

Arm writing with Space then capital A (or the write cell beside rec on the transport) and every control you turn while the song plays is written into its automation lane — by keys, mouse, a learned MIDI knob, the Deck or a mixer fader; a control with no lane gets one. Space then capital W picks touch (writes while you move, then glides back to the lane) or latch (holds your last value until you stop). Each pass round a loop replaces only where you moved; a whole run is one undo step, and u while it plays scraps the run. Moves land exactly when you made them, a stream of moves is kept to a few clean points, and a plugin reading back its own value is never mistaken for you. Mute throws flip what you hear, so a second m unmutes.

## 0.3.166 — The harmonizer in tune, sub-bass that follows, and returns that say so

The pitch shifter's harmonizer now lands on the note: it used to drift up to a semitone and a half off and lose a little level, and now every shift is within half a cent. Tape and the harmonizer also keep sub-bass in tune down to 30 Hz, so an 808 or a low bass note moves with the rest of the beat; tape's delay grows from 39 to 48 ms to do it, the mix still lines up, and on an armed track you play through it says which mode answers quicker. The harmonizer no longer roughens held chords — its character comes from feedback, delay and detune. Its search costs the same at any sample rate, so 96 and 192 kHz sessions stay smooth.

A return now says what it is: the top line reads "return A · send bus" or "MASTER · whole mix", and a return nothing sends to says "nothing sends to A · turn up send A", so effects meant for the whole mix don't end up somewhere silent.

## 0.3.165 — Automation lanes

Draw how any control moves across the song. Press A on the tracks pane and a lane opens under each track; c picks what it drives — the fader, pan, a send, mute, any synth knob, any effect knob or a plugin's knob. Click to add a point, drag to move it, drag across empty lane to draw a ramp, right-click to delete; with the keys, Enter takes the lane, h/l walk the grid, j/k set the value, a adds a point, , and . bend a segment and | makes it a step. Turn an automated knob yourself and its lane steps aside (it goes grey and an orange auto lights on the transport); Backspace plays one lane again, Space then capital R plays them all. Moving or copying a section takes its automation with it, and exports and freezes play every lane exactly as you hear it. What the clips have always had — mod wheel, bend and aftertouch inside a clip — is now called controller lanes.

## 0.3.164 — The limiter

A new effect, limiter, for a track, a return or the master. It looks ahead and never lets a peak over its ceiling, including the peaks that land between samples, so a master set to −1 dBTP stays there. Four styles shape it: clean is transparent and leaves bass untouched, punch keeps drums lively, loud pushes hardest, glue holds a mix together. Gain drives it, ceiling sets the line, release sets how it lets go, and an optional clip takes the very tips off first. Listen matched hears it at the loudness you started with, and delta plays only what it takes away. On the master it shows the gain reduction over the last few seconds, the song's loudness and how much Spotify, Apple Music and YouTube will turn it down, and A sets the gain to land the song at −14 LUFS (u takes it back). Its 6 ms delay is reported and the mix stays in time.

## 0.3.163 — The pitch shifter

A new effect, pitch shifter 1, moves a track, a return or the whole mix up or down by semitones and cents, and every mode lands in tune. Tape, the default, sounds like a warm tape varispeed and is quick enough to play through; harmonizer has the classic 1970s harmonizer character, with feedback for the endless falling spiral and a detune for width; clean is the most transparent, for whole mixes, and can keep a voice's character when you shift it. Glide moves the pitch smoothly. Its delay is reported and the rest of the mix is held back to match, so everything stays in time; changing mode while playing moves the whole mix together without a gap. Twelve sounds come with it.

Stopping now also silences a held-back track's tail at once instead of letting its last moment play out.

## 0.3.162 — Sidechain you can see, keyed off one drum

The compressor's sidechain has its own section: pick what ducks this sound from a list, listen to that key on its own, and filter it so kicks key cleanly. A drum kit and a sampler offer each of their pads as a key, so a bass can duck only for the kick and not the snare; an ordinary synth track offers itself as a whole. The meter shows the pumping as it happens.

## 0.3.161 — No more ghost notes, easier note edges

Recorded notes no longer come back doubled with ghost copies that hang on. A keyboard plugged in by USB and also cabled into an audio interface's MIDI in was heard twice; Phosphor now spots two inputs copying each other, says so once, and keeps one of each note. Controllers you've mapped and the Deck are never filtered. A key still held when you stop ends where you stopped.

Notes are easy to stretch and shorten with the mouse: the last part of a note moves its end, the first cell of a longer note moves its start, and a short note stretches from just after it, while a click there still draws. Edges follow the pointer and land on the nearest grid line; # in the piano roll turns snap off. Selected notes move as a set and never pick up notes they pass over.

## 0.3.160 — The time processor

A new effect, time processor 1, inspired by a classic 1970s stereo analogue time processor: two bucket-brigade delay lines of 0.5 to 50 ms with a sweep, for flanging (through-zero too), chorus, doubling, vibrato, a rotary speaker and short echoes. It models the hardware's clocked delay chips, so long delays darken and the pitch glides as the clock moves, with the compander's breathing and gentle hiss; feedback is bounded and can sing without ever getting louder than it should. Its face is laid out like the front panel: line A, line B, sweep, routing and output, with live sweep dots and an input headroom meter. Fourteen sounds come with it, and it renders exactly as it plays.

## 0.3.159 — The mixer

Space 4 opens a mixer with every track side by side, then the returns, with the master on the right. Each strip has HIGH, MID and LOW knobs (the mid sweeps from 100 Hz to 8 kHz) and a low cut, its sends in percent, a pan knob, mute, solo and arm, and a tall fader with a stereo meter that holds its peaks. Move with h, l, j and k, press Enter to hold a knob or fader and turn it, Backspace puts it back; or drag anything with the mouse and double-click to reset. A song whose EQs are flat sounds exactly as it did.

Tracks are now numbered 1, 2, 3; returns keep their letters A, B, C, and the master is M. The master page links to the mixer.

## 0.3.158 — No more stuck notes

Holding a note and then selecting another track, a return or the master no longer leaves the note droning forever. A note now ends on the track it started on, whichever track you have moved to; held notes keep sounding until you let go, and new notes go to the track you picked. The sustain pedal lifts where it went down, chord, arpeggio and Tonnetz effects let go of every note they made, and a note bent with the wheel keeps its bend through its release.

## 0.3.157 — Sends, returns and a real master

Returns and the master open like any track: their effects can be added, turned, bypassed and removed, and effects on a return are fully wet. Add up to eight returns with a on a return row, name them with n, and delete them with d; one u brings a return back with its effects and every send. Each track sends to the returns in percent: its effects panel has a Sends block, one row per return with a bar and a number, then + new return; h and l move 1%, H and L 10%, or type the number or drag. The track row shows its sends at a glance under their letters. Returns have their own pan and a pre/post switch.

The master has a page of its own: big meters, the safety limiter and how hard it works, loudness in LUFS and true peak, and rows for its level, mute and a mono check. Effects copy and paste between tracks, returns and the master with y and p, whole chains with Y and P.

## 0.3.156 — Long clips, and a ruler that explains itself

The piano roll handles long clips. z and Z zoom out and in, from a single beat to the whole clip; w shows the whole clip, or just what you've highlighted, and w again goes back. A strip across the top shows the whole clip with the part you're looking at boxed: click or drag it to move, drag its end to zoom. The sideways wheel, a trackpad swipe or Shift+wheel scrolls through time, and Ctrl or Alt+wheel zooms. G jumps to a bar, ( and ) open the previous or next clip on the track without leaving the roll, and the header says where you are, like "clip 2/5 · bars 9-16 of 64". While the song plays the roll turns its page with the playhead; scrolling by hand pauses that until g.

The ruler (Space T) says what each row is for and what every change did: a tempo at bar 1 is the whole song's, a tempo or time signature at a later bar changes it from there, and the message names the bars. Time signatures can be typed as 3/4, 3 4 or 3-4, and land on the right row even when typed on the tempo row. Click a row to put the cursor there, right-click for its menu. On the chords row, f makes the current track follow the chords.

Motion now starts on full. Players on calm are moved to full once; Space * puts it back.

## 0.3.155 — Motion, live lanes and two new themes

The screen now moves with the music. As the playhead strikes notes in the piano roll, sparks spray from them and the sounding notes glow; a short glow travels with the playhead along the tracks and the song strip; the transport names what is sounding, with its chord, and shows little activity bars for drums, instruments and effects. On a wide screen, the box beside the piano roll becomes a road of lanes while the song plays, one per track, with notes falling to a hit line and lighting as they land. Space = opens a stereo scope and a spectrum; Space * sets motion to off, calm or full, and off keeps the screen exactly as it was.

Two new themes: Paper, black and grey ink on off-white with one orange for whatever is live, and Manila, sepia and rust on a mustard card.

## 0.3.154 — The Wavetable, and a count-in you can see

A modern wavetable synth joins the instruments: two wavetable oscillators with up to sixteen unison voices, warps, a sub and noise, two filters, three envelopes, four LFOs you can draw, four macros and a modulation matrix. Press a on any knob to route something to it, or drag a source onto it; routed knobs show a ring that moves. 49 tables of our own and 100 patches in ten banks come with it, every one played clean across the keyboard. Press i to bring in a wavetable from a WAV, a .wt or an MP3, e to draw your own, and w to keep one in your library.

The count-in now shows on the transport at every width, next to the metronome, with record, loop and the click beside it, where on most screens they had been hidden. Click it to choose off, 1, 2 or 4 bars, or press Space C. Arm record and press play, or press R: the bars click down, even with the metronome off, and the take starts exactly on the downbeat, keeping notes and the pedal you started a moment early. Esc cancels and leaves nothing changed.

## 0.3.153 — The CS-80

The Yamaha CS-80 joins the instruments: eight voices, each two complete synths with their own oscillator, high-pass and low-pass filters, the CS-80's initial-and-attack-level filter envelope and the sine that skips the filters, plus the sub oscillator, ring modulator and chorus. All 22 factory voicings were read slider by slider from the owner's manual chart, and 16 more voicings come with it. Press a key harder on a keyboard with key pressure and only that note brightens; the ribbon bends from wherever you touch it and springs back. On a tall enough screen you can drag the ribbon strip with the mouse, or drag up on a held key to press it harder; o jumps to the same control on the other channel and y and p copy a whole channel.

Every instrument with banks now shows its bank right above the patch, with where you are in it ("3/8"): select the bank and press h or l, click or scroll it, or right-click the patch for a bank menu. When stepping patches comes back round to the start of a bank, the bottom line says so and how to change bank.

The Junos no longer thump or push the speakers: a narrowed pulse wave left the output off centre, louder than the note itself on many patches, and it is now centred. On the B3 the percussion no longer ticks at the start and end of every note, the release click is softer than the press, the click has less fizz, and a faint whistle that rode along with every C is gone.

The B3 organ's level knob now tops out at +8 dB instead of +10, so its loudest registrations no longer reach the limiter; songs that set it above the middle play up to 2 dB quieter there.

## 0.3.152 — The B3 organ

A Hammond B-3 with its Leslie joins the instruments. 91 tonewheels turn on their own gears, so every note carries the B-3's slightly-off tuning; nine drawbars a set on two manuals and pedals, key click, percussion that behaves exactly as the service manual describes, scanner vibrato and chorus, expression and drive, and a spinning horn and drum at the measured speeds. Its face is its drawbars: dial 888000000, pull bars with j and k or the mouse, and t switches the Leslie between slow and fast. 28 registrations come with it, including the B-3's own preset keys. Holding every key costs no more than holding one.

The audio engine now does nothing but make sound: instruments, effects, sampler pads, patterns, tempo and chord changes are all prepared before they reach it, and what they replace is put away elsewhere.

## 0.3.151 — The Juno-106, and keys you can lean on

The Roland Juno-106 joins the instruments with all 128 factory patches, stepped bank by bank. Its engine follows the 106's own chip: everything moves 236 times a second, the fastest attack has the 106's click, the envelopes match the measured times from 13 ms to over 25 seconds, the high-pass filter's bottom position boosts the bass, and the filter opens far brighter than the 60's. Poly 1, Poly 2, unison, portamento and the bender are all there.

The Juno-60 now answers the pitch wheel (two semitones) and the mod wheel (vibrato), its resonance rings in tune, unison and chords start from free-running voices as the hardware does, and the lever's vibrato no longer waits for the LFO delay.

Key pressure (polyphonic aftertouch) from a keyboard that sends it is now kept: played live, recorded onto each note, carried when notes are moved, copied or transposed, drawn in the piano roll's new poly at lane, saved in songs and MIDI files, and passed to CLAP and VST3 plugins.

Recording is safer. Finishing a pass no longer works inside the audio engine, a loop's new take still plays from the first beat of the next pass, several tracks stopped at once never lose a take, and if recording ever runs short of room it says so. New tracks are built before they reach the audio engine.

## 0.3.150 — The right-click menu, every time

Right-clicking while a menu is open now moves the menu to what you clicked, instead of only closing it, so every right-click opens one. On a Mac, Ctrl+click opens the menu too, where your terminal passes it through (in iTerm2: Settings, Pointer, "^-Click reported to apps"), and Shift+click or Option+click adds a clip to the selection. The bar numbers have a menu of their own: loop this bar, add a section, end the song here, snap and grid. A right-click where there is no menu says so.

## 0.3.149 — Right-click menu, snap and grids

Right-click a clip, a few selected clips, an empty stretch of a track or a track's name for a menu of everything you can do there, each with its key beside it: cut, copy, paste here, duplicate, split, loop, unlink, rename, mute, freeze, delete and more. Pick with the mouse, or with j/k and Enter. The ? key opens the same menu from the keyboard, and Space ? from anywhere.

Clips now snap to the edges of other clips, the playhead and the loop brace when you bring them within a column, and the bar names what they met. Pick the grid clips snap to with the ` key or the menu: auto (follows the zoom, as before), bar, 1/2, beat, 1/8, 1/16, 1/32, or the triplets 1/4T, 1/8T and 1/16T. # turns snap off for free moves and cuts, and the ruler says so. Both are saved with the song.

J and K widen a clip selection to the tracks below and above. Changing snap, the grid, the metronome, count-in or take mode now counts as an unsaved change, so quitting asks first.

## 0.3.148 — Clips pass each other

A clip you drag now passes over the others on its track and lands where you let go, the way every DAW does it. If it lands on another clip, the clip you moved wins and the covered part is cut away; the bar says what will be cut before you let go, and one u brings it all back. Linked copies are never cut: the outline turns red and says how to unlink. Moving with h and l stops once at a neighbour's edge, then the next press goes past it, and a run of presses undoes as one step. Paste, duplicate and Ctrl-drag follow the same rule instead of refusing for lack of room.

Select several clips by drawing a box on an empty part of a track, or with Ctrl+click, then copy, delete, cut or drag them together. J and K move a held clip to the track below or above, and p on a track's name pastes at the playhead. Zoomed out, h and l move by the grid you can see, very short clips stay their length, and the view follows a clip moved off screen.

## 0.3.147 — Drag clips anywhere, and copy the usual way

Clips drag the way you would expect. Press anywhere on a clip and drag: before, its first and last cells quietly trimmed or stretched it instead, and the row under it missed it altogether. The trim and stretch handles are now just the bottom corners of a wider clip, and they light up when you point at them. Drag a clip up or down to move it onto another track, at the beat under the pointer, with an outline showing where it lands; hold Ctrl to drop a copy. A track that cannot take the clip turns the outline red and says why, and dragging near the top or bottom scrolls to more tracks.

Ctrl+C, Ctrl+X and Ctrl+V now copy, cut and paste, and Ctrl+Z and Ctrl+Y undo and redo, alongside y, p, u and Ctrl+R. With nothing to copy, Ctrl+C asks whether to quit, and Ctrl+C again leaves. Cmd works too in an iTerm2 profile set up as the README shows.

Removing, moving or editing a clip no longer frees memory inside the audio engine, so long recordings can't make the sound stutter when you change them.

## 0.3.146 — The same key, the same sound

The Tonnetz no longer surprises you. Pressing the same key twice in a row now plays the same chord again: a new repeat knob is set to stay (walk is the old way, where every press moves on), and songs made before keep walking. Your sound card's buffer size no longer changes what a quick roll plays, and a rolled minor chord never flashes major first: one start key sounds its root and fifth at once and the third follows within 30 ms unless a second key names the chord. A lone pad always plays the same note. Pads mode has a new look with a full-width keyboard under the grid lighting the exact notes you hear, with their names, so you can learn every chord you find.

Synth programs now stay in their bank. On every instrument h and l step through the programs of the bank you are in and come round inside it, and H and L change bank, keeping the program number. The program control shows its number (prog 07, or 07 lead on the TEO-5 with its category), the whole program name fits again, and typing a number goes straight to that program.

## 0.3.145 — Tonnetz chord colours

The Tonnetz's 7ths switch is now a chord knob that colours every chord it plays: triad, 7th, in key, 9th, 11th, 13th, 6th, add9, dom7, sus2, sus4, dim, dim7, half-diminished and augmented. "In key" gives each chord the seventh it has in your start key, with the dominants a player expects (G7, and D7, E7, A7 and B7 leading into the key). Big chords are voiced to move as little as possible and fit your range, up to six notes, and the panel names every chord in full: Cmaj9, Am11, G13, B°7, C+. Songs that had sevenths on or off play exactly as before. Nothing the Tonnetz plays goes above C8 or below C1 any more, so the top keys of the grid stay musical.

## 0.3.144 — Tonnetz grid mode

A new grid mode for the Tonnetz turns the keyboard into a map of chords: every key plays one fixed chord, so you can learn where chords live the way you learn a guitar neck. Each octave is a row of twelve neighbouring chords, major and minor in turn, so keys side by side share two notes and sliding along sounds smooth; the octave above is the next row up the map. Low keys play their chords low and high keys play them high, and an 88-key keyboard reaches every major and minor chord in several registers. F4 plays the start chord, with its family around it. A keys knob chooses one (the newest key sounds, gliding smoothly from the last) or stack (every key you hold sounds its chord together, without cutting the notes they share). The map lights every chord you hold and names it. Simple, layers and pads work as before.

## 0.3.143 — Your settings are safe, and the Tonnetz fills the keyboard

Your settings could have been lost: config.json was written straight over the old file, and a damaged one was replaced on the next change, taking every setting with it. Every file Phosphor writes for you, settings, songs, versions, presets, MIDI maps, practice progress, now goes to a temporary file first and only replaces the old one once it is whole. A damaged settings file is set aside, never overwritten, and the last good copy comes back; a file Phosphor cannot open is left alone. The bottom bar tells you if either happens.

The Tonnetz now uses the whole keyboard. Each octave is a layer of its own: the lowest keys put a bass note under the chord, then the start chord, single moves, two-step moves to the chords further out, named progressions such as the tritone substitute and the backdoor cadence, moves that land with sevenths, ninths and sus colours, and voicing keys at the top. On a smaller keyboard, your octave buttons take you between layers, and the panel lights the one you are in. A new pads mode turns a Launchpad or any pad grid into the map itself: three touching pads make a chord, the same shape in every key, and the arrows scroll the grid. Songs made with the first Tonnetz open and play as before.

## 0.3.142 — Tonnetz

A new MIDI effect that turns a keyboard into a way of walking from chord to chord. The Tonnetz is a map of the twelve notes where every small triangle is a chord and neighbouring triangles share two notes, so stepping from one to the next moves just one note a little. Play a key below the split to choose where you start, then each key above it is a move: D flips major and minor, E and A step to the chords next door, F and G move by fifths, and the rest slide by thirds. Every new chord takes the voicing that moves the least, so anything you play sounds smooth and connected. The panel draws the map with your chord lit in the middle, each neighbour labelled with the key that reaches it, and the path you have walked; click a triangle to jump there. Bass notes, sevenths, latch and the range are knobs. The walk starts again from your start chord at the top of each clip, so what you export is what you hear.

## 0.3.141 — The playground as a canvas, with effects on loops

The playground is now a canvas. Drag a circle by its name to anywhere you like and it lands where you let go; v moves the circle under the cursor with h/j/k/l, and u undoes any move. Chains are drawn as wires from one circle to the next, with an arrow showing which way the set goes; drag from a circle's port (the small dot on its right) to another circle to link them, click a wire to set its transition, and a chain that goes back round shows its loop. Pressing a circle's ring still launches it at once.

Every loop can carry its own effects: the same EQ, compressor, reverb, delay, tape and vintage sampler a track has. The circle you last picked or launched is the active one, marked on the canvas; Tab opens its effects to add, turn and bypass, exactly as on a track, with the mouse or the keys. A loop's effects play on whichever deck it lands on and in your headphones when you cue it, and their tails ring out when it stops. B turns a loop's effects off and on, and y and p copy an effect from one loop to another.

## 0.3.140 — Every theme readable

Faint text is gone from every theme. Each word on screen, in all fifteen themes, now stands out from its background at least as much as the web's accessibility standard asks (WCAG AA, 4.5 to 1), and meters, knob rings, notes and the cursor reach 3 to 1. Each theme keeps its own colours, only brighter or deeper where they were too dim, so the Phosphor theme still looks like itself with its dB numbers, buttons and lane names now easy to read. Notes still show how hard they were played, each velocity its own shade, and muted tracks still look muted.

## 0.3.139 — Six new themes

Space V now cycles through fifteen themes. New: Koehler, vim's high-contrast classic, white on black with bright colours; SynthWave, neon pink, cyan and yellow on deep purple; Contrast Dark and Contrast Light, built for reading, where every word on screen is held to at least 4.5 to 1 against its background and lines and meters to 3 to 1; Console, a vintage studio desk in VU amber and cream; and Scope, an oscilloscope's phosphor green with amber highlights. Your theme stays as it was. The piano keys, playhead, solo light and loop brace now take their colours from the theme, so they read on a white background too.

## 0.3.138 — Chains, and the set recorded

The playground can now play a whole set. Press L on a circle, then pick the one that follows, to chain them: numbers show the order, and a link back to the first makes the set go round. Press t on a linked circle to set how the next comes in: how many times the loop plays, how many bars before its end the next starts, and how long the mix runs. When the moment comes the next circle starts on deck B exactly on its bar, the mix runs, and B becomes A for the next link. While A plays to the room, E plays that link in your headphones only, at its real timing, so you can hear it and adjust it before it comes. When a loop is added, Phosphor guesses where its first beat is; g shows the start of the recording so you can move beat one by ear, and , . < > nudge a playing deck that drifts. Press b to record the set, exactly as it leaves the speakers, to a wav in your export folder; it never overwrites a file, keeps everything if the disk fills, and carries on in a second file past what one wav can hold.

## 0.3.137 — The playground

A new screen for playing loops live: Space then x (or click playground at the top left). Each loop is a circle showing its name, tempo and bars; press a to add one, from a wav or mp3 file or from one of your song's clips, so you can play live over it. Click a circle or press Enter and it starts on the next bar on deck A, with a ring that drains as it plays; the next one goes on deck B. Drag the crossfader, or press m to mix A into B over eight bars ([ and ] change that), and when A ends B becomes A, ready for the next. Every loop follows the song's tempo, so they stay in time. Press e to hear a circle in your headphones first, once Space G sets where the cue goes. Circles can be named, copied, deleted (it asks) and undone, and they are saved with the song. Space x again goes back; the decks keep playing.

## 0.3.136 — The razor, and a beat from clicks alone

Clips can be cut in two. Press S on a clip to split it at the playhead, or press t (or click the scissors beside + add) for the razor: a line follows the pointer, a click cuts there, and h/l with Enter cut from the keys. Notes crossing the cut end there, a recording plays on seamlessly across it, and one u puts the clip back whole.

A whole beat can now be made with the mouse alone: a menu button at the top left opens everything the Space menu holds, + add puts in a track, undo and redo sit under it on a wide screen, and a double-click on an empty lane makes a clip there. The README walks through it in twelve steps.

Also: clips are numbered in the order they sit in the song, even after a recording; a note no longer hangs when its clip is shortened, cut or removed behind the playhead while playing; and the audio setup (Space G) has a cue output, for headphones on outputs 3/4 or split across the ears, ready for the playground coming next.

## 0.3.135 — Every fader in the mixer

The send buses and the master now show a fader beside their meter, like every other track, and it holds with Enter, turns with h/l, drags with the mouse and undoes with u. A group's fader, pan and sends now hold and drag too. Before this only a controller could change these levels. Each send and the master also show their fx cell, so the cursor lands on something you can see and click.

## 0.3.134 — Drag any knob

Click and drag now turns every control on every instrument, effect, MIDI effect and plugin, in the panel, the face and the narrow strip alike, and a track's fader, pan and sends too. Drag whichever way you start: up or right turns it up, down or left turns it down, and the way you start is the way it goes, so a little wobble never nudges it. The EQ's low and high cuts drag too (up and down sets their Q), double-click a band to hold it and drag any of its six settings, and the chord and arp panels scroll so every row is reachable in a small window. A switch or a picker steps through its choices as you drag. Every key works exactly as before.

## 0.3.133 — Velocity, and the last of the mouse

The piano roll can now edit velocity. Press A and a lane of stems opens under the notes, one per note, as tall as it is loud. k and j make the notes at the cursor louder or softer (K and J in bigger steps), r ramps a highlight from its first note to its last, d puts them back to the default. Click a stem to set it, or drag across the lane to draw a line through every note you cross. On the grid itself , and . change the note under the cursor (< and > in bigger steps). [ and ] still step through the mod wheel, bend and the other controllers, and those lanes now take clicks and drags too. The Deck's Automation screen is now called Lane.

The mouse's last pieces: drag the sampler's trim markers and chop cuts, press Esc during any drag to call it off and put everything back, Ctrl+drag (or Alt+drag) a clip to drop a copy, and click or drag the knobs on the step grid and the sampler pads.

## 0.3.132 — Keys and clicks together

The keys and the mouse now always work together, with nothing to switch. A click no longer asks you to leave a mode first: clicking away from the ruler, the loop brace, edit mode, a control search or a waiting MIDI learn leaves it the way its key does, keeping your work, and then does what you clicked. A click past a held knob, fader or clip lets go of it and acts. The computer keyboard (Ctrl+K) stays on while you click around, and keys pressed by a click or the Deck never play notes (the Deck's Back still leaves it). Right after a click, h/j/k/l and the arrows carry on from what you clicked. Shift with an arrow now does what the capital letter does (H/L, J/K) wherever those exist.

## 0.3.131 — Drag what you would press

The mouse now reaches everything. Drag a knob or fader up and down to turn it (a whole drag is one undo step), and double-click an instrument or effect knob to type a value. Drag an EQ band's number around the curve, and wheel it for Q. Click a rack slot's dot to bypass it, drag slots to reorder the chain. Every list is clickable: the add browser, presets, files, plugins, versions, undo history, practice drills; double-click opens. Questions get y and n buttons, and a stray click never answers one.

In the editors: click the piano roll to draw a note and keep dragging to set its length; drag notes to move them, drag their end to stretch, Ctrl+drag to box-select several, right-click to delete, and click a note to hear it. Click steps in the step grid and drag to paint a row. Drag a clip to move it, its ends to stretch or trim it. Drag the loop brace, click a section to jump to it, and click a sampler pad or Chordulator key to play it. Everything refuses where its key would, with the same words, and every drag undoes as one step.

Also: moving or stretching highlighted notes with the keys now keeps the highlight on them, and on a frozen track moving notes asks to unfreeze first. The piano roll scrolls exactly when the cursor reaches its edge, at every window size.

## 0.3.130 — Click what you would press

Phosphor now works with a mouse too, while every key works exactly as before. Click a pane to focus it, a track to select it, a clip to pick it (double-click opens it), a tab to switch to it; click mute, solo and arm, the transport's play, record, loop and click; click the Space menu's items and help topics. Every key shown in the bottom bar is a button: click it and it does what the key does. The wheel scrolls whatever is under the pointer and never changes a value. Hover over something and the bottom bar says what a click will do. Space then M (a capital M) turns the mouse off and remembers it, and --no-mouse turns it off for one run; to select text with the mouse on, hold Shift while dragging (Option in iTerm2). Knobs, menus and the editors come next.

## 0.3.129 — Time keeps moving with no sound card

With no working audio output — a server, a fresh WSL install, a sound card that drops out — Phosphor used to sit still: the playhead, the step sequencer and recording only move when the sound card asks for sound. Now a silent clock keeps time in their place, so everything moves as it should, and the transport shows SILENT in red with a note on what to do. If your sound card stops calling for more than a moment, the clock takes over, and hands back the moment it returns. Running with --no-audio now keeps time too. On WSL, the README has a short "No sound" section with the two steps that route sound through to Windows.

## 0.3.128 — Touch-ups

Small fixes after a look at every screen. On a small screen the playhead no longer writes over a track's name as it passes. Tape and Vintage Sampler 1 now have their own little picture in the effects chain like the other effects: tape shows the loop its tape traces, changing with drive, saturation and bias, and the vintage sampler shows its steep, dark frequency response.

## 0.3.127 — See what every knob does

Instruments and effects now draw what their knobs do, from the sound's own maths. The synths (Phosphor Synth, Juno-60, Jupiter-8, Odyssey, Little Phatty, Prophet-6, TEO-5) show their filter, envelopes and LFO; the DX7 shows its algorithm and operator envelopes. Their panels are grouped into sections you jump between. The effects chain shows a small picture of each effect; the EQ is drawn tall; the compressor shows its curve with a live dot riding it, its gain reduction and a history; the delay draws its repeats, and an LFO its wave with a moving dot. The EQ, compressor, reverb, delay and the synths open on a face — one big picture with eight knobs under it — and v swaps between the face and the full panel, remembered for each kind of device. Every face uses the keys the rest of Phosphor does: j and k pick, h and l turn, H and L take bigger steps, [ and ] turn the page, { and } go to the next device, Enter types a value. On the EQ, j and k pick the band and h and l move its frequency; hold a band with Enter to reach its gain and shape.

## 0.3.126 — The main screen glows

The main screen, redrawn. A two-row transport with beat lights that fade like phosphor, the position in big dot-matrix digits, and a strip of the whole song in its section colours with the loop and the playhead; a count-in counts down there in red. Track headers grow with your window, up to the name, the instrument and patch, a fader and a smooth meter with a held peak and a clip light; H and L move a held fader 6 dB. Sections get a row on the ruler, and the piano roll's keys light up while their notes sound, with a note panel on wide screens. The Space menu is a grouped sheet that says what each item does, and / searches every action and key. Adding a track is a new browser: families, instruments grouped by sound with their real patch counts, a card with a picture and the patch names, / to search every patch, recents and favourites — and your own drum kits. The Chordulator now draws the chord on a keyboard, with what your right hand played and where it landed, and the fingers practice room is redrawn: a big keyboard, a word for every note, a timing picture around the beat, streaks and a tempo ladder.

## 0.3.125 — Space Space plays

Press Space twice to play or pause, from anywhere: one Space still opens the menu, and Space again plays, the way a musician's hand expects. Esc closes the menu. When you change a value — turn a knob, move a note, nudge the tempo — what changed glows for a moment in the theme's accent and fades, so you see exactly what you just did. The EQ's curve now joins up on steep slopes. This is the first step of a bigger refresh of the whole screen, with more to come.

## 0.3.124 — A clearer screen

A round of fixes found by looking hard at every screen. The meters now hold a level and fall back smoothly instead of only flashing on peaks. Labels that were nearly invisible — play, loop, count-in, keep, the keys in the hint bar — are readable in every theme, and an on state is now brighter than an off one. Text that has to be cut ends in … so you can tell. The EQ draws each band's number on the curve at its real frequency. Drum kits with their own sounds name their strips and piano-roll rows by sound (kick lvl, snare 12) instead of an 808's bd and sd. Opening a song selects its first track, so the keyboard plays what you see; a clip's picture no longer depends on where it sits; knob bars keep one width; readings like 800ms are no longer cut; starting to record keeps the piano roll where you scrolled it; and a leftover settings panel no longer hangs around the effects tab.

## 0.3.123 — Vintage Sampler 1

A new built-in effect: Vintage Sampler 1, the sound of a late-80s 12-bit sampler. Its grain, a little buzz on quiet tails, steep dark filters, a brilliance control for the top end and real aliasing when you narrow the bandwidth, which also shows the sampler clock it stands for (10.0k · 25k clock). It is built clean: no stray out-of-tune tones, no clicks when you turn a knob, and the same sound at every sample rate. An optional hiss lets quiet tails fade like real gear, and a mix knob blends it in parallel without going hollow. Add it from a track's effects with a.

## 0.3.122 — Chordulator

A new MIDI effect for synths and plugin instruments: the Chordulator. Play a chord with your left hand below the split (C4 to start) and Phosphor works out what it is, in any inversion, with the lowest note as its bass; the chord holds when you let go. Everything your right hand plays above the split then lands on that chord's scale, or on its chord notes only, so nothing clashes, and a held note keeps its pitch when the chord changes. The panel names the chord your left hand is holding, and the left hand can sound or stay silent. Add it from a track's effects with a, then chordulator. Recordings keep what you played, so the effect stays live, and c bakes it into the notes. Each track now holds three MIDI effects (chord, chordulator, arp), y and p copy and paste them between tracks, and the chord devices no longer go on drum tracks.

## 0.3.121 — Platinum Backline and Lo-Fi

Two new drum kits. Platinum Backline is Platinum Era's companion: eighty-eight 808s, toms, hand percussion, rims, snaps, shakers, cowbells, triangles, chimes and cymbals, one on every key of a piano. Ten 808s, each its own kind (short and punchy, a clean ring, a long glide, distorted, a slide) and each in tune at every velocity; twenty-nine percussion sounds from a tick and a woodblock up to a cuica and a taiko. An 808 cuts a ringing 808, and tune on the bd strip retunes them to your song's key. Put Platinum Era on one drum rack and Backline on another. Lo-Fi is forty-seven dusty, warm, laid-back drums from C2 up: ten kicks, fourteen snares, a clap and a snap, eleven closed hats, two open hats, a shaker and seven found sounds — sticks, a swipe, jingles, coins, keys. Both kits name their kick, snare and hats, so a new step-sequencer track on them starts with rows that play them. The jazz, funk and studio kits are retired: a song that used one opens on LinnDrum and says so, and MIDI files now import on LinnDrum. The README opens with a video tutorial.

## 0.3.120 — Platinum Era

A new drum kit: Platinum Era, eighty-eight produced, mastered drums in the style of 2000s hip hop — big sub kicks, tight bright snares and claps, crisp hats — one on every key of a piano, A0 to C8. Fifteen kicks, twenty-five snares, twenty-one claps, fourteen closed hats and thirteen open hats, each family in one run from its shortest, tightest sound up to its biggest. The kit names its main kick, snare, clap and hats, so a new step-sequencer track on it starts with rows that play them, and every note outside the keyboard is silent. Every kit now does this: change a sequencer track's kit and its rows follow to the new kit's kick, snare and hats, in one undo step, and a MIDI file exported from a kit laid out its own way writes its drums on the standard notes so it plays right anywhere. Every sound is synthesized, tuned against the measurements of recorded drums, and every velocity is its own take, down to a real ghost note. The decay knob on the kick and hat strips shortens the sounds and reads how much it keeps. Turn a drum rack's kit knob to the end to find it.

## 0.3.119 — Basement Twelve

A new drum kit: Basement Twelve, dusty and boom bap-inspired, played through a modelled SP-1200 — the 12-bit, 26 kHz sampler behind a lot of late-80s and 90s hip hop. Twenty sounds, laid out by family from middle C: four kicks, six snares (a crack with room, a fat pitched-down snare, a ghost, a rimshot, a cross-stick, a clap on a snare), four hi-hats, ride and crash, and shaker, tambourine, conga and a vinyl stab. The usual drum notes play the matching sound, so the step sequencer and MIDI files work straight away, and every other note is silent — no filler. Played softly, the snares really sit back, so ghost notes work. Turn a drum rack's kit knob to the end to find it.

## 0.3.118 — Play your computer keyboard

No MIDI keyboard to hand? Press Ctrl+K and the letters play the selected track, laid out the way Ableton and Logic do it: a s d f g h j k l are the white keys from middle C, w e t y u o p the black ones, z and x move the octave, c and v the velocity. Record, keep what you played and step-record all work just as with a MIDI keyboard; Backspace undoes, and arrow keys up and down pick the track. In terminals that report key releases (kitty, Ghostty, WezTerm, iTerm2, foot, Windows) chords and held notes work; elsewhere it plays one note at a time. Not on QWERTY? Press r and tap your keys once, and Phosphor remembers them. Also: keys pressed in quick succession are now all handled before the screen redraws, so fast playing and held keys feel snappier, especially over SSH and on a Raspberry Pi.

## 0.3.117 — An LFO on any knob

Point at any knob and press ~ to make it move by itself, in time with the song: a synth's cutoff, an effect's mix, a plugin's control, a track's fader, pan or sends. It starts as a gentle sine, one cycle per bar; press ~ again to shape it — sine, triangle, saws, square or sample-and-hold, synced to the beat or free in Hz, with depth and phase. The knob shows ∿ and a marker riding along its bar, while the setting you made stays put: that is what's saved, and muting or removing the LFO puts the knob back exactly. Exports sound the way you heard it. Every LFO is listed under the track's effects in [trk fx], and every change undoes.

## 0.3.116 — Linked clips

Clips can now be linked: one part, in many places. Hold a clip and press D to lay a linked copy right after it, or Y to yank a linked copy and p or P to lay it down on any track. Edit any copy — notes, length, its loop — and every copy changes with it, in one undo step. Linked clips show their number and a group letter (3≡A), and holding one lights up its copies. Press c on a held copy to print it as a clip of its own. The plain y, p and d still make independent copies, so nothing links unless you ask.

## 0.3.115 — A song key, and looping clips

Your song can now have a key. On the transport, the key cell next to the tempo sets one (like D dorian, or C minor pentatonic); any track whose follow cell is set to scale then stays in it, wherever the chord track has no chord of its own. The piano roll shades the key's notes, and f folds it down to just those rows, so every note you draw is in key; notes already outside it stay, shown in red. New scales: locrian, major and minor pentatonic, and blues. Clips can now loop: hold a clip and press o, then stretch it with L and its first bars repeat across the whole length, so a 3-bar idea can run against 4-bar sections. Edit the loop once and every repeat changes. Also: notes hidden by shortening a clip are now kept when you save, so stretching it again brings them back even after reopening the song.

## 0.3.114 — Euclidean rhythms

Every row of the step sequencer can now spread its hits evenly, Euclidean style: on the row's panel, the hits knob turns 3 hits over 8 steps into the classic tresillo, 5 over 16 into a rolling groove, and so on — the patterns found in rhythms all over the world. The rot knob, or < and > on the grid, slides the whole row a step at a time, with every hit keeping its pitch, accent and chance. The result is ordinary steps, so you can still edit any of them by hand, and every turn undoes.

## 0.3.113 — Plugins, tested against Steinberg's own

Phosphor's VST3 hosting has now been tested against all 56 of Steinberg's official example plugins, and Steinberg's Host Checker reports no errors. That testing found and fixed: releasing one note of a chord ending the whole chord on some synths; a reopened song's plugins showing (and re-saving) their default settings; a newly added plugin's panel showing values it didn't actually start with; plugins with names in other languages not appearing at all; plugin scans taking the slow path for every plugin built with Steinberg's tools. Messages that plugins print no longer scribble over Phosphor's screen (on macOS and Linux they go to Phosphor's debug log), plugin readings are never cut mid-number, and the rescan says how many instruments and effects it found. Also: closing the terminal or a shutdown signal during start-up now always hands the terminal back cleanly.

## 0.3.112 — Join the Phosphor Discord

Phosphor has a Discord: https://discord.gg/jqp2dR6FCN — the place to talk music and Phosphor, ask for new features, report bugs and share what you've made. Come say hello. The README now opens with it, and with a short tour of everything new: your own VST3 and CLAP plugins, audio recording, export to WAV, MP3 and MIDI, tempo changes, MIDI files, time-stretch, arranging, the chord track, keep-what-you-played, saved versions, undo history and chance. Also fixed: `phosphor --export` now renders at the song's own sample rate, the one it was last played at, so it writes the same file the export panel does.

## 0.3.111 — Chance: notes that sometimes play

Notes and sequencer steps can now play only some of the time, to keep a pattern alive. In the piano roll's edit mode (Space+E), `%` steps the note (or the selection) through 100, 90, 75, 50, 25 and 10 percent; on the step grid `%` does the same for a step, and the step panel has a chance knob. A note left to chance draws shaded. The dice are fair but not random: play from the top and you hear the same notes every time, and each time round the loop they're thrown again — so an export, a freeze, a print and a MIDI file all hold exactly what the first pass played. A chord step comes or goes whole. Old songs open and save unchanged. Also fixed: stretching a clip back after shrinking it now keeps its notes' mute.

## 0.3.110 — Undo history

Space+Z opens your undo history: every step you've taken, newest first, with how long ago and which one you last saved. Move with j/k and press Enter to take the song to any point — back or forward — and listen; the card stays open so you can flip between versions of an idea by ear, and nothing is lost until you make a new edit. u and Ctrl+R still step one at a time. Also fixed: a knob turned just after an undo could merge into the step the undo uncovered, so a later redo wiped the new change; and in a small terminal the Space menu now scrolls to show every entry.

## 0.3.109 — Keep what you played, and never lose a song

**Keep what you just played — Space+K** (Shift+K). Played something good without recording? Space+K keeps it: everything you played on that track since you pressed play lands where you played it; in a loop, the last time round lands in the loop; stopped, the phrase since your last pause lands as a new clip at the playhead's bar. It never erases anything, record quantize applies, one u takes it back, and a "keep" light on the transport shows when there's something to keep. Shift+REC on the Deck does the same.

**Saved versions — Space+U.** Phosphor now keeps copies of your song as you work: every five minutes while it changes, the file each save replaces, before a plugin loads, whatever "open anyway" or "quit anyway" would throw away, and when the terminal closes. They live in a visible folder beside the song (`song.versions`), and share the song's audio rather than copying it. Space+U lists them; Enter goes back to one (your current state is kept too), and Ctrl+S makes it the song. If Phosphor ever closes unexpectedly, the next start offers the copy back. The newest 20 are kept, plus one a day for two weeks.

## 0.3.108 — Everything working together

A pass over how tonight's features meet, found by building one song with all of them. Quitting with unsaved changes now asks first. Typing a `u` or a `'` in a search or a name types it, instead of undoing or jumping. A section copied before grouping tracks pastes back onto the same tracks; groups and buses never take clips. A MIDI export follows group solo and mute like the audio does. Tracks being played live stay in time with plugin delay during playback, the count-in waits for it too, and an export asks before going on without a missing plugin. Frozen tracks ring out in an export, a freeze goes stale only when the tempo changes where its audio plays, undoing a freeze re-arms the track, and Esc only cancels a freeze from its own row. Stamping a section with no chords clears the chords under it, and a stamp past the end moves the end. A MIDI file imported into an empty song keeps its sections. Undoing a move of a stretched loop never plays it at the wrong speed. Every recorded take, frozen file and sampler take shares one record of which file holds which sound, so undo can never bring back the wrong audio. A song opened and saved again is now byte for byte the same file. The progression list shows every progression with its chords in the key you pick. In a small terminal the top bar drops whole fields instead of cutting a number, the selected track stays in view, and in a big one more tracks show. The README, help and controls list everything.

## 0.3.107 — Beats stretch every loop

A loop set to beats sync now always follows the song's tempo. Very short hits — clicks, rimshots, tight hats — weren't being found, so a loop made of them played at its own speed; they are found now, and a loop with no clear hits at all (held chords, a pad) is cut on its own beats instead, so it still follows.

## 0.3.106 — Plugins: CLAP and VST3

Phosphor now plays third-party plugins — CLAP and VST3 instruments and effects. Space+A lists "plugins" at the bottom, and the effect menu does too: type to filter, Enter adds one. The first time, Phosphor scans your plugin folders safely, one plugin at a time in a separate process, so a broken plugin is skipped with a reason rather than taking Phosphor down; Space+G rescans. A plugin's controls appear in the ordinary Phosphor panel, in the plugin's own words ("12.0 dB"): j/k pick, h/l turn, `/` finds a control by name, M learns any control to a MIDI knob, every change undoes, and Space+W keeps presets per plugin. Plugins save their full state with the song; a plugin that isn't installed keeps its place in red, silent, with its settings kept for when it is. Plugins that add delay (look-ahead limiters, linear-phase EQs) are compensated automatically, so every track stays in time — except the track you're playing live, which stays immediate. Plugins follow the tempo map and the chord track like built-in instruments, and exports and freezes match playback exactly. If a plugin crashes Phosphor while loading, the next start offers the copy of your song saved just before and asks before loading that plugin again. Native plugin windows aren't shown; the panel is the plugin.

## 0.3.105 — The chord track

Space+T's ruler gains a chords row: one lane of chords the rest of the song can follow. `a` types a chord at the cursor (Cm7, F#maj9, Bb7b9, C/E, N.C. — a name it can't read is refused in words), `r` learns one from what you hold on the keyboard, and `P` stamps a saved progression in any key (h/l picks the key). A chord lasts until the next; Enter picks one up and H/L change where it ends; `d` deletes (it asks); y/p copy and paste; everything undoes, and chords travel with sections when you move or copy them. Each instrument track has a follow cell after its arm switch: off, scale (notes snap to the chord's scale), chords (to its chord tones) or voicing (played chords re-voiced onto the current chord, with the chord's bass). Follow bends what plays, live and from clips, while recordings keep what you actually played; `c` prints the followed notes into the clip. The piano roll shades the current chord's tones and scale, the top bar shows the chord at the playhead, and the chord effect can take its key from the chord track. Drum racks and sampler pads never follow. Exports and MIDI exports play exactly what you hear.

## 0.3.104 — Loops follow the song's tempo

Samples, loops and recordings can now follow the song's tempo. Each pad layer and audio clip has a `sync` setting — off, beats, smooth or repitch — and the tempo it was made at. Load a loop and Phosphor guesses its tempo (from a "100bpm" in the file name, else from its length in whole bars, else from its hits) and sets it to beats; one-shots and recordings start off. Change the song's tempo and the loop is stretched to match in the background, keeping its pitch: beats keeps every hit crisp and on the grid, smooth suits pads and vocals, repitch speeds it up like tape. Audio clips follow tempo changes and ramps exactly. On a pad, the sync and bpm controls take h/l (H/L halve or double, or type a number); on an audio clip, `w` steps sync and `<` `>` `{` `}` set its tempo. A "…" shows while a stretch is being made, the sound plays as before until it is ready, every change undoes, and exports and freezes play exactly what you hear. Chopping a loop straight from a file guesses its tempo too.

## 0.3.103 — Arranging: sections, groups and freeze

Space+T's ruler gains a sections row. `a` marks a section at a bar and names it (intro, verse, chorus…), `n` renames, `d` deletes (it asks), and Enter puts the loop brace round it so y/x/p work on it. `J`/`K` swap a section with its neighbour — its notes, recordings, tempo changes and signatures move with it, as one undo — and y/p copy and stamp a section. `e` marks where the song ends; export stops there. While playing, `'` and a digit jump to that section at the next bar (at once when stopped; Esc cancels). Section names show on the lanes and in the top bar. Groups: Shift+J/K select tracks and `g` groups them under one strip with its own fader, mute, solo, pan, sends and effects — muting the group silences everything in it, sends included; `f` folds it, `G` ungroups. Freeze: `F` renders a track to audio in the background (progress, Esc asks to cancel) and plays that instead, so its instrument and effects stop costing processor; the row says `frz`, editing asks to unfreeze, a tempo change since freezing plays it live until you refreeze, and a frozen track plays exactly what the live one did. Everything undoes and is saved with the song; old songs open unchanged.

## 0.3.102 — Record real audio, and MIDI files in and out

You can now record a voice, a guitar or any microphone. Space+A → "Audio track · voice, guitar, mic" makes a track that arrives armed on input 1; R records exactly as it does for notes, with the count-in, the loop and punch-in. Each loop pass stacks as a take on the same clip — `[` and `]` pick the take, `j`/`k` set the clip's gain — and every take is one undo. The track header shows the input (Enter cycles in 1 → in 2 → 1+2) and a meter that holds red after a clip; `i` turns monitoring on and off (off to start with a laptop's own mic and speakers, so it doesn't howl). Space+G is the audio setup card: input, output, meters, a test tone, and the measured latency with a nudge — recordings are placed by the measured round trip, so they land in time. Recordings are 24-bit WAVs kept beside the song, recording over two clips folds them into one take stack, a disk too slow to keep up fills the gap with silence and says so, and export, mute, solo and effects treat audio tracks like any other. Also new: MIDI files. Space+I imports a .mid into the song (each part on the nearest sound, drums on a Drum Rack, one undo takes it all back), Space+O opens a .mid as a new song, and the export panel writes a .mid (`phosphor --export song.phos song.mid` too), with held notes and controller values carried into a loop-brace export. Opening a song over unsaved changes now asks first, and the help list scrolls in a small terminal.

## 0.3.101 — Tempo changes and time signatures

A song can now change speed and metre. Space+T opens the ruler above the tracks: move along it with h/l, pick the tempo or signature row with j/k, press `a` and type a tempo (like 128) or a signature (like 7/8) to put a change at that bar, `d` to delete one (it asks), Enter to pick a change up and h/l to carry it, and `r` to turn a tempo change into a smooth ramp to the next one. Bars renumber after a signature change, the metronome clicks the new metre (7/8 counts 2+2+3), the piano roll and the track lanes draw the right bar lines, and the sequencer, the arpeggiator and tempo-synced delays follow the tempo as it changes. `+` and `-` change the tempo under the playhead. Every change undoes and redoes, changes copy and paste with y/p, and exports play the changes exactly as you hear them. Old songs open and save exactly as before. Also: a typed tempo like 70.1 no longer creeps down by a hundredth each time you save, and in a small terminal every mode's keys now fit the hint bar.

## 0.3.100 — Export your song

Space+B exports the song to a file you can share: a 24-bit WAV by default, or 16-bit (dithered), 32-bit float, MP3 at up to 320 kbps, or a WAV and an MP3 together, at the song's own rate or 44.1 or 48 kHz. It renders faster than real time without playing, from bar 1 to the end of your last clip, and lets reverb and delay tails ring out instead of cutting them off. Files land in a visible Music/Phosphor folder, and the panel remembers your choices for each song, so exporting again is Space B Enter. A progress bar shows the bar it is on, Esc cancels and leaves nothing behind, an existing file is never replaced without asking, and the panel warns you when tracks are muted or soloed. When it finishes, it tells you the length, the peak level and the loudness in LUFS. You can export just the loop brace too, and `phosphor --export song.phos song.wav` does the same from a terminal, over SSH or on a Raspberry Pi. Also fixed: the master's volume and mute now actually change what you hear — they were saved and shown but never applied — and a song keeps its master and send mutes; names with dots in them, like "mix v1.2", now keep every part of the name.

## 0.3.99 — Lighter on the processor, and ready-made for the Raspberry Pi

The DX7 now costs noticeably less to play: its six operators work out their waveforms with a method of their own instead of the general-purpose one that took half of a held chord's time, and the difference from before is far below anything that could be heard or even measured in the output. The engine also hands work to your computer's cores in one round instead of two when no track's compressor is keyed from another track, which is most songs. Every Phosphor release now comes with a ready-to-run download for the Raspberry Pi 4 and 5 and other 64-bit ARM Linux computers, so a Pi needs no Rust and no hour-long build: unpack it, install it, run it. `phosphor --benchmark` also measures more fairly on a Mac. The Phosphor Deck's build kit is complete: a step-by-step guide, case plates, printed caps and pads, and firmware to drag onto the Pico.

## 0.3.98 — Any controller, taught in a second

Phosphor now works with the MIDI controller you already own — an Akai, an Arturia, a Novation or any cheap pad-and-knob box — not only its own Deck. Point at a control and press `M`: an instrument's control, a track's volume, pan or send, or the record, loop or metronome switch. Then move a knob or hit a pad on your controller, and that knob or pad does it from then on. `Space+C` lists everything that can be taught, including play, stop and next or previous track, and `d` forgets one after asking. A knob follows the track you have selected and remembers a different control for each instrument; it picks the value up instead of jumping it; endless knobs are recognised on their own; and every move undoes like the same move from the keyboard. What you teach is kept between sessions, and controls you have not taught — the mod wheel, the sustain pedal, the keys — work exactly as before.

## 0.3.97 — Lighter instruments, quiet tails, and a speed test for your computer

Most instruments now take less of your computer to play — the TEO-5 about an eighth less, the Phosphor Synth, Juno-60, Little Phatty and hall reverb about a tenth, the rest a little — and not one sound changes: all 7,418 factory sounds and control moves were checked bit for bit before and after. Long fading tails on the Prophet-6 and TEO-5 delays no longer drift into the tiny numbers that slow many processors down as a sound dies away; the only difference is in values far below anything a speaker could play. And `phosphor --benchmark` now tells you whether a computer can keep up: it plays a busy song through the real engine for about half a minute, on one core and then on all of them, and says in a sentence whether there is plenty of room, just enough, or not enough — the thing to run on a Raspberry Pi before building on one.

## 0.3.96 — Your own drum kits, and a deck that lights up

A sampler's pads can now be saved as a drum kit of your own: `Space+W` on a sampler track has a "save pads as a drum kit" row, and the kit keeps its own copy of every sound so it works in every session from then on. On a Drum Rack, the kit knob steps past the eighteen built-in kits into yours by name, one undo step like any other turn. To change a kit, Enter on it in the same list puts it on a sampler's pads to edit; save it again under the same name and every Drum Rack playing it hears the new version. `d` deletes a kit after asking "Delete drum kit …? y/n". A song that uses a kit keeps its own copy, so changing or deleting the kit later never changes a song made with it, and loading a Drum Rack preset plays the machine kit it names. The Phosphor Deck's buttons now light to match the screen — PLAY, REC, LOOP and the rest, the function target and track mode you chose, muted, soloed or armed tracks, and the steps that are on when the pads are a step grid. The deck's circuit board also gains the two files JLCPCB needs to assemble it, with a step-by-step guide to ordering one.

## 0.3.95 — Clips you can read, a song you can scroll, sections of any size

Clips in the track lanes are now tinted capsules with a small picture of their notes inside, low notes low and high notes high, so a bass line, a chord part and a drum pattern look different before you open them; the empty boxes are gone. The lanes are a window on the song instead of a fixed sixteen bars: `z` and `Z` zoom from one bar to 128 across, `[` and `]` scroll, and the lanes follow the clip you are on, the loop brace and the playhead, so nothing past bar sixteen is out of reach. The loop editor makes sections of any size quick to copy: type a number before a key to repeat it (`8L` stretches the brace eight steps, `4p` stamps four copies as one undo), `c` wraps the brace round a clip on your track whatever its length, `a` round the whole song, `z` zooms the lanes to fit it, and the grid goes down to a thirty-second. While you edit, the brace shows as a band down every track exactly as wide as it is. A terminal window shrunk to nothing, or nearly, no longer crashes Phosphor; it asks for more room and carries on when it gets it.

## 0.3.94 — Sounds stop when you play the next key, and waveforms you can read

A sound brought onto a sampler pad — loaded, chopped or recorded — is now mono by default, so a long sample stops the moment you play any other key instead of having to be waited out; set a pad to one-shot when it should ring on under the next. A chop's break slices are mono too, while its melodic feel still lets held keys ring together, and in keys mode a zone made from a fresh pad stops when you let go of the key so chords still work. Sessions you already saved keep exactly the trigger modes they had. Every waveform — under the pad panel, in the trim strip and on the chop screen — is now drawn upward with each moment's loudness solid inside its peaks, so a loud finished mix shows its hits and gaps instead of one solid block, and a long note's swell and fade are plain to see. A panel row with a long heading, such as a keys-mode zone's, no longer runs one cell past the edge of the screen.

## 0.3.93 — 0.3.92, building on current Rust

0.3.92 would not build with the newest Rust compilers, which treat one pattern in the new multi-core engine as an error; installing it with an up-to-date toolchain failed. This release is the same engine with that pattern written out the way current Rust requires — nothing about how Phosphor sounds or behaves changes.

## 0.3.92 — Every core, and the sound stays exactly the same

Phosphor now spreads its tracks over all of your computer's cores instead of doing everything on one, so a song with many instruments and effects has far more room before the audio drops out — a busy eleven-instrument song that used a fifth of one core now uses under a tenth, and its worst moments are three times calmer. Nothing about the sound changes: every sample is identical however many cores play it, and a test holds it to that. On Linux, Phosphor also asks for real-time scheduling so other programs cannot delay the audio, if your account is allowed it. `PHOSPHOR_AUDIO_THREADS=1` runs everything on one core, as before.

## 0.3.91 — Every MIDI device at once, plugged in whenever

Phosphor now listens to every MIDI keyboard and controller you have plugged in, all at once, instead of only the first one it found when it started. Devices can come and go while it runs: plug one in and within a couple of seconds the bottom bar says it is connected and it plays; pull it out and the bar says so, with nothing to restart. A keyboard set to MIDI channel 16 also plays normally now — before, its notes could be mistaken for presses on the Phosphor Deck controller, which is now recognised by its own port name rather than its channel.

## 0.3.90 — Copy a pad to another key

On the sampler, `y` copies the pad under the caret — every sound on it and every setting — and `p` on another key makes that key an exact copy, replacing what was there. `Y` copies just the one sound under the layer cursor, and `p` adds it to the key's own sounds instead. The copy works across keys and across sampler tracks, costs no extra memory because the copies share their audio, and every paste is one step of undo and redo; in keys mode the same keys copy a zone's sound.

## 0.3.89 — The chop plays itself back, and every key has one name

The chop screen gains a clip row: set it to yes and landing a chop also writes a clip that plays the slices back in the recording's own timing, loud hits loud and quiet ones quiet, on the next free bar — play it and you hear the recording, move its notes and you have rearranged the break. One undo takes back the slices and the clip together, and if the break is not at the song's tempo the message says how many bars it runs. Every screen now names notes the same way, with middle C as C4: the sampler used to call it C3 while the piano roll, chord device and sequencer said C4, so the same key had two names. Sampler pads and zones read one octave higher than before, a chop starts on C2, and new recorded takes are named to match; older sessions open unchanged.

## 0.3.88 — Chop a recording across the keys

On the sampler, `c` chops the sound on a pad across the keyboard, one slice per key from C1 up, and `C` does the same for any recording in your samples folder. Cut where the hits are — listening to everything, or only the kicks, the snares or the hats, so a break can be cut from kick to kick — or on a beat grid, or into even slices; turn the sensitivity, keep only the strongest few to fill one octave, grab any cut and move it by ear. The keyboard shows in amber where the slices will land and in red any key already holding a sound, which a chop never overwrites; `c` lands it as one undo step, and every slice shares one copy of the recording, saved as one file.

## 0.3.87 — One file, one copy, however many pads play it

A session now decodes each sample file once when it opens, however many pads or zones use it, and every one of them shares that single copy — just as they did before the save. Until now each pad decoded its own, so a kit using one recording in many places reopened holding that many copies of it: harmless for a drum kit, but a long break spread across the keyboard would have come back at dozens of times its size and taken as long again to load. Different spellings of the same file count as the same file, a missing file is reported for every pad that wanted it, and the memory line reads true after a reload.

## 0.3.86 — The app tells you what changed, and when there's more

Phosphor now keeps you current on its own. The first time you run a version you have not seen, a small card sums up what changed — read straight from a changelog that ships inside the binary, so it works offline and is always right for the version in front of you. And once a day, in the background, it quietly checks crates.io; when a newer build is out it shows one dismissible line telling you to run the install command to get it. The check is pure-Rust and never blocks startup, offline is silent, and `PHOSPHOR_NO_UPDATE_CHECK=1` turns it off entirely.

## 0.3.85 — A mono trigger, and the save cursor on your own session

When you open the save picker with a session already loaded, the cursor now lands on that session's own row, so reaching for the list finds your project under the cursor instead of a neighbour you might overwrite by reflex — and Enter still saves straight over it with no question. Each sampler pad also gains a third trigger mode beside one-shot and gate: mono, which plays like a one-shot but is cut by the next note played on any pad. Only one mono voice ever sounds and it is always the newest, giving last-note-wins monophony across the whole instrument — exactly what a monosynth bass line or an 808 glide wants.

## 0.3.84 — Saving over what you had is one key again

A save flow got tangled by the sampler's own bookkeeping: a session's `.samples` sidecar folder sorted to the top of the save picker, so Enter walked into it and dropped a second copy of the session inside. The sidecar folder is no longer listed in the open or save pickers, and the save picker now offers the open session's own name in the name line — so Enter saves straight over your file with no overwrite question, while typing the first character replaces the offer for a spin-off saved beside it. Overwrite still asks before clobbering a different existing file.

## 0.3.83 — Time cannot bend silently any more

A player reported everything playing at half speed while every number on the screen stayed right; the culprit was a mono output device, on which the stereo engine advanced the transport at exactly half rate. The audio stream now bridges any device to the engine's stereo — mono folds the pair, wider devices get the front pair — so time is permanently out of the device's hands. A build that cannot keep up stretches time the same way, so the DSP crates are optimized even in dev builds and the engine counts its own missed deadlines into a top-bar warning. New always-on tests measure the metronome and a song's notes in rendered audio at both common device rates, so the clock can never quietly regress.

## 0.3.82 — The pad shows its hand

The sampler stops keeping secrets. A pad recorded from an instrument now names its source right on its panel, the filled-pad list marks which pads carry a source, and pressing `i` on such a pad reopens a picker that returns you to it with patch and panel intact. Under the parameters sits a compact waveform of the selected sound, the trimmed region bright and the cut ends dim, and in the trim strip `w` hugs the sound — one press pulls both markers to the audible edges. Building it fixed a long-standing bug: the automatic tail-trim on recorded takes had never actually worked, so takes always kept their dead air.

## 0.3.81 — One home for every session, and a save that shows you where

A player saved a project and could not find it again, because saving and opening could disagree about where projects live depending on the launch directory. Now every session lives in one home (`~/.phosphor/sessions`, or `%APPDATA%\phosphor\sessions` on Windows) and both pickers answer from the same rule. Saving grew the same little file tree opening has: walk to any folder, type the name into the name line, and Enter saves there — with a y/n ask before an existing project is overwritten. Projects saved under the old rule remain openable.

## 0.3.80 — Dial the sound you are about to record

Press `i` on a pad and pick an instrument, and now while source mode is on you can Tab over to the `[inst]` panel and edit that instrument's real patch — every knob in its own units, heard live, because the synth genuinely is in the track's slot. Dial the sound, Tab back, record, and the take renders through what you made; land it as a phrase and the hosted instrument adopts the same panel. This also closes a quiet hazard where the panel kept showing the sampler's own two knobs while the slot held a synth, so turning "level" could silently change the patch.

## 0.3.79 — Nobody types a path any more

Space+O now opens a file picker: your projects folder listed right there, `j`/`k` to walk it, Enter to open, and from the first letter you type the list narrows live (at which point the arrows take over and the footer says so). Saving asks for a name, not a path — type it and the project lands in the folder the picker looks at. On the sampler, `a` browses your samples folder the same way, with your session's own recorded takes pinned one Enter away, and the old typed-path prompt is a keypress away behind `/`. This release also carries a platform-by-platform Quick Start for Windows, macOS and Linux.

## 0.3.78 — The sampler, finished

`cycle` joins the pad panel, so five snare takes stacked on one pad play in turn instead of machine-gunning the same one. Phrases now remember the sample rate they were captured at and play at pitch on any device, wide zone edits ship the whole keyboard as a single command, and the pad and zone lists carry a memory line naming what your kit holds. Under the hood every clamp and constant the engine and interface once spelled separately lives in one place, and the workspace's warning count fell from forty-seven to eleven. This closes the sampler arc that began at v0.3.72: eighty-eight pads, external WAVs, resampling any built-in instrument, audio and phrase layers, chromatic zones, trim, round robin, and sessions that carry all of it.

## 0.3.77 — Phrases, and four QA scalps

In source mode, `p` flips what `r` lands: audio renders your take to a buffer, while phrase keeps it as notes and replays it live through one child instrument hosted inside the sampler — a pad can carry a whole chord stab at a fraction of the memory. Phrases obey everything a sampled layer does — polyphony cuts them, choke groups stop them, gates release them mid-flight — and sessions carry them inline as notes with the child beside them. Four fixes from an adversarial QA sweep land too: a confirm now freezes the pad it names, a session that fails to open no longer strands the sampler silent, root-learn cannot survive a trip through source mode, and a full pad still opens its load prompt so a typed path can never run as key commands.

## 0.3.76 — Keys mode

`K` on the pad map flips the bed from pads to keys: zones, a span of keys sharing one sound transposed from a root. `w` throws a zone across the whole bed, `o` takes the octave, `s` splits a zone at the caret, and Enter locks the span brace so `h`/`l` and `H`/`L` walk its edges. The root arrives three ways — recorded from a single-pitch take, read from the filename, or played — and overlapping zones retune their lent layers by the distance between roots so everything sounds the pitch you play. Under the hood a zone materializes onto its keys as reference-counted handles, so an 88-key zone costs refcounts, not copies.

## 0.3.75 — Record the machine into itself

On any pad, `i` picks a source — the Rhodes, the DX7, any synth in the house — and the track slips into source mode where your keys play that synth live. `r` arms, you perform, `r` lands it: with the transport stopped the take is free and auto-trimmed to just before the first sound; with it rolling the take is whole bars that loop clean on the seam. The render is offline and deterministic and runs through the track's MIDI effects, so a take through the arp sounds like what you heard. Takes are saved as float WAVs in a sidecar folder beside the session, and Save As carries the recordings along to the new home.

## 0.3.74 — The trim strip

Press `t` on a loaded pad layer and its waveform crosses the whole pane — trimmed region bright, cut ends dim, markers on the edges. `h` and `l` walk the start point, `H` and `L` the end, and `j`/`k` go deeper down a ladder of nudge units from bar to single sample, figured against the file's own sample rate. Zero-crossing snap is on by default, `r` plays the region in reverse, every nudge of the start auditions from the new start so you find the attack by ear, and a whole nudge run is one undo step. Underneath is a new audition path that sounds exactly one layer on dedicated voices, with loop seams made of two crossing edge fades so a dialled-in loop plays clean.

## 0.3.73 — The pad map

A sampler track now opens on a pads tab: the full 88-key bed drawn across the screen with a caret over the current pad, filled pads in the track's colour carrying their layer count, and a knob panel in the same grammar as everything else. Free, `h` and `l` walk the bed and `H`/`L` jump an octave; `j`/`k` pick a control, Enter holds it, and held, `h`/`l` turn it. Every edit records undo at the right grain — knob sweeps fold to one step, removals stand alone and can always be taken back — and undoing a deleted sampler track now brings its whole kit back. Under the hood the keyboard band and knob panel became shared widgets that the practice room and step sequencer draw through too.

## 0.3.72 — Type a path, hear the pad

The Sampler stops being a phosphor synth wearing a name tag. Underneath is a new engine: 88 pads, each stacking up to eight layers of shared PCM, with one-shot and gate triggers, per-pad polyphony, choke groups, pitch over ±48 semitones, ADSR, non-destructive trim, reverse, and the invisible manners that separate a sampler from a click generator — cubic interpolation, edge fades, native-rate compensation and a proven allocation-free audio path. Pick Sampler from the instrument menu, play a key to choose its pad, press `a` and type a path, and the take lands as a layer. Sessions store paths rather than audio, and a file that moved keeps its pad and its settings with a note in the status bar instead of silently losing the kit.
