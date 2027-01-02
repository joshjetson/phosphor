# Troubleshooting

[Phosphor](../README.md) › Troubleshooting · [All the docs](../README.md#all-the-docs)

This page helps when something is not working as you expect. It covers
whether your computer can keep up, what happens when there is no sound, and
short answers to the questions new players ask most.

**On this page**

- [Will my computer keep up? — phosphor --benchmark](#will-my-computer-keep-up--phosphor---benchmark)
- [No sound, or nothing moves (WSL, servers)](#no-sound-or-nothing-moves-wsl-servers)
- [Right-click does nothing (iTerm2, Terminal, tmux)](#right-click-does-nothing-iterm2-terminal-tmux)
- [Common questions](#common-questions)

---

## Will my computer keep up? — `phosphor --benchmark`

Run `phosphor --benchmark` on any computer — a laptop, a Raspberry Pi —
before you rely on it for music. It plays a busy song (every instrument,
effects, sends and a loop recording) through Phosphor's real sound engine
for about half a minute, first on one core and then on all of them, and
times every block of sound against the time it has. Then it says, in a
sentence, whether that computer has plenty of room, keeps up, or will
break up on a song that heavy. Close other busy programs first: anything
else using the processor makes the result look worse than it is.

## No sound, or nothing moves (WSL, servers)

With no sound card to play through, Phosphor keeps time on its own: the
playhead, the step sequencer and recording all move as usual, you just
hear nothing. The bottom bar says `no sound` once and the top bar shows
**⚠SILENT** in red for as long as it lasts. The meters still move — they
show what would be playing. Exporting is unaffected: it never used the
sound card. If a working device stops answering partway through, the same
thing happens, and when it comes back the sound does too.

**WSL on Windows.** WSL 2 with WSLg (Windows 11, or `wsl --update` on
Windows 10) carries sound to Windows through PulseAudio — WSLg sets
`PULSE_SERVER` for you — but Phosphor speaks ALSA, which needs a bridge
to it:

```bash
sudo apt install libasound2-plugins pulseaudio-utils alsa-utils
printf 'pcm.!default { type pulse }\nctl.!default { type pulse }\n' >> ~/.asoundrc
```

The `>>` adds the two lines to the end of `~/.asoundrc`, making it if
there is none, so nothing you already have there is lost.

Then check: `speaker-test -c2 -t sine` should play a tone (Ctrl+C stops
it), and `pactl info` should name a server. If `pactl info` fails, WSLg is
not running — update WSL and restart it with `wsl --shutdown`. Once the
tone plays, start Phosphor again.

`--no-audio` keeps time the same way, without the warning.

## Right-click does nothing (iTerm2, Terminal, tmux)

`?` always opens the right-click menu from the keys, for the clip or track
the cursor is on, and `Space` then `?` opens it from anywhere. That needs
no setting. A right-click with the mouse only works if your terminal
passes it on to Phosphor, and some keep it for their own menu.

**iTerm2.** As it comes, iTerm2 keeps right-clicks (and two-finger clicks
on a trackpad) for its own menu, even while Phosphor reads the mouse. To
pass them on, open **iTerm2 → Settings → Pointer → General** and tick
**"Right click reported to apps, does not open menu"**. To use
`Ctrl`+click as a right-click too, tick **"^-Click reported to apps, does
not open menu"** just above it. The change works straight away. Until you
tick it, Phosphor says so on the bottom bar the first time you click in a
session. Also check **Settings → Profiles → Terminal → "Enable mouse
reporting"** is ticked (it is by default).

**Terminal (macOS).** Mouse reporting must be on: **View → Allow Mouse
Reporting** (`Cmd`+`R`). Terminal may still keep a right-click or a
`Ctrl`+click for its own menu. If it does, use `?`.

**tmux.** Add `set -g mouse on` to `~/.tmux.conf` (or type it after
`Ctrl`+`B` `:`). tmux then passes right-clicks on to Phosphor. The
terminal tmux runs in must pass them on too, so in iTerm2 the tick above
is still needed.

**Over SSH.** The settings that count are the terminal's on the computer
you type at.

**The window version** (`phosphor --gui`) needs none of this: right-click
always reaches Phosphor there — see [Window version](setup.md#window-version-optional).

**Checking what your terminal sends.** In the same terminal, outside
Phosphor, run:

```bash
printf '\e[?1000h\e[?1006h'; cat -v
```

Right-click anywhere in the window. A line like `^[[<2;40;12M^[[<2;40;12m`
means the terminal passed the click on (the `2` is the right button). No
text, and the terminal's own menu instead, means it kept the click. Press
`Ctrl`+`C`, then run `printf '\e[?1000l\e[?1006l'` to stop the reporting.

To see what reaches Phosphor itself, start it with `PHOSPHOR_DEBUG=1
phosphor`, right-click a few times and quit. Then `grep MOUSE
phosphor_debug.log` in the folder you started it from lists every press
and release it read, for example `Down(Right) at 39,11`. The first lines
also say whether Phosphor found iTerm2 keeping right-clicks.

---

## Common questions

- **I hear no sound.** If the top bar shows ⚠SILENT, Phosphor found no sound card to play through — see [No sound, or nothing moves](#no-sound-or-nothing-moves-wsl-servers).
- **I hear nothing over SSH.** The sound plays on the machine Phosphor runs on, not the one you type on — see [Overview](getting-started.md#overview).
- **My MIDI keyboard does nothing.** Phosphor listens to every keyboard at once, and the bottom bar says `MIDI: <name> connected` within a couple of seconds of plugging one in — see [Plugging in MIDI gear](setup.md#plugging-in-midi-gear).
- **How do I play with my computer keyboard?** Press `Ctrl+K` and the letters play the selected track — see [Play your computer keyboard](setup.md#play-your-computer-keyboard--ctrlk).
- **Right-click does nothing, or opens my terminal's menu.** Press `?` for the same menu. In iTerm2, Phosphor notices on your first click and names the setting to tick: *Settings → Pointer → General → "Right click reported to apps"* — see [Right-click does nothing](#right-click-does-nothing-iterm2-terminal-tmux). In the optional window (`phosphor --gui`) right-click always works.
- **Does Phosphor use power while I'm not playing?** Much less than it used to. With a song open and nothing playing, the screen is only redrawn when something on it changes (well under 1% of a core), and instruments and effects with nothing to play rest — see [Using every core](setup.md#using-every-core).
- **Is there a version in its own window?** Yes, as an option: `phosphor --gui`, the same screens and keys with sharper drawing and a glow. The terminal version stays the main one — see [Window version](setup.md#window-version-optional).
- **How do I undo?** `u` takes back one step and `Ctrl+R` redoes it (`Ctrl+Z` and `Ctrl+Y` work too), and `Space+z` lists every step — see [Undo history](saving-and-undo.md#undo-history--spacez).
- **Where are my songs saved?** `Space+s` saves into the sessions folder inside Phosphor's own folder (`~/.phosphor`, or `%APPDATA%\phosphor` on Windows) — see [Where files live](saving-and-undo.md#where-files-live).
- **A settings file got damaged.** Phosphor never writes over it: it sets it aside and brings back the last good copy — see [If a settings file gets damaged](saving-and-undo.md#if-a-settings-file-gets-damaged).
- **The screen looks cramped.** Phosphor fits itself to small terminals and shows more on bigger ones — see [The main screen](getting-started.md#the-main-screen).
- **Will my computer keep up?** Run `phosphor --benchmark` and it tells you in a sentence — see [Will my computer keep up?](#will-my-computer-keep-up--phosphor---benchmark).
- **How do I get the newest version?** Run `cargo install phosphor-studio --locked`, or on Windows download the same link again — see [Staying up to date](getting-started.md#staying-up-to-date).

See also: [Getting started](getting-started.md) · [Setup](setup.md) · [Saving and undo](saving-and-undo.md)
