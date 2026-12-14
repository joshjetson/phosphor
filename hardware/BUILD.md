# Build a Phosphor Deck

A step-by-step guide for someone who has never built electronics before. You
do not need to understand the circuit. You need a soldering iron, patience,
and about two weekends.

**What you end up with:** a USB controller with 8 knobs, 8 faders, 16
velocity-sensitive pads, 61 buttons and 42 lights, that Phosphor recognises
the moment you plug it in.

**Be honest with yourself about one thing:** nobody has built one yet. The
design has been checked by software from every angle software can check, but
the first builder is also the first tester. That is why step 1 is a small,
cheap test on a breadboard before you spend real money.

---

## What it costs

| | Roughly |
|---|---|
| Step 1: breadboard test kit | $40 |
| Tools, if you have none | $130 |
| Main circuit board, assembled by JLCPCB (you get 2) | $280 |
| Case plates (top and bottom) from JLCPCB | $80–140 |
| Knobs, faders, switches, pad sensors and the rest | $130 |
| 3D-printed caps and pads | $85–130 |
| Shipping from several shops | $40–60 |
| **One Deck, after the test, not counting tools** | **about $650–800** |

Prices checked December 2026. The second Deck from the same orders costs far
less, because the second assembled board is already paid for.

---

## Step 0 — Tools

| Tool | Where | About |
|---|---|---|
| Pinecil V2 soldering iron | [Ameridroid](https://ameridroid.com/products/pinecil-v2-soldering-iron) (US) or [Pine64](https://pine64.com/?p=158078) | $42 |
| USB-C charger, 45 W+ with 20 V (a laptop charger works) | any | $25 |
| Rosin-core solder, 0.8 mm (0.031") | [DigiKey Chip Quik RASW.031](https://www.digikey.com/product-detail/en/chip-quik-inc/RASW.031-2OZ/RASW.0312OZ-ND/9681986) | $9 |
| Flux pen | [Adafruit 3468](https://www.adafruit.com/product/3468) | $8 |
| Flush cutters | [Adafruit 152](https://www.adafruit.com/product/152) | $7 |
| Tweezers | [SparkFun 10603](https://www.sparkfun.com/products/10603) | $5 |
| Desoldering braid (for mistakes) | [SparkFun TOL-09327](https://www.sparkfun.com/solder-wick-2-5ft-generic.html) | $3 |
| Multimeter | [SparkFun TOL-12966](https://www.sparkfun.com/digital-multimeter-basic.html) | $22 |
| Small Phillips screwdriver (PH1) | any | $6 |
| Safety glasses | [SparkFun](https://www.sparkfun.com/sparkfun-safety-glasses.html) | $5 |

Not sure how to solder? Watch any "how to solder through-hole" video first and
practise on the breadboard kit's spare header pins. Every joint on this
build is the easy kind: a wire through a hole.

---

## Step 1 — The breadboard test (do this first)

One button and one light, wired to the same chip the real board uses. If
this works, the firmware, the wiring rule and Phosphor all agree, and the
expensive parts will too.

### Buy

| Part | Where | About |
|---|---|---|
| Raspberry Pi Pico 2 **with headers** | [SparkFun DEV-29127](https://www.sparkfun.com/raspberry-pi-pico-2-with-headers.html) | $7 |
| Breadboard, full size | [Adafruit 239](https://www.adafruit.com/product/239) | $6 |
| Jumper wires, male-male | [Adafruit 758](https://www.adafruit.com/product/758) | $4 |
| 74HC165 shift register, DIP-16 | [DigiKey SN74HC165N](https://www.digikey.com/en/products/detail/texas-instruments/SN74HC165N/376966) | $1 |
| NeoPixel (SK6812) breakout, 5-pack | [Adafruit 1312](https://www.adafruit.com/product/1312) | $8 |
| Header pins for the NeoPixel | Adafruit 392 | $5 |
| 10 kΩ and 330 Ω resistors, 5 of each | [DigiKey 10 k](https://www.digikey.com/en/products/detail/stackpole-electronics-inc/CF14JT10K0/1830374), [330 Ω](https://www.digikey.com/en/products/detail/stackpole-electronics-inc/CF14JT330R/1830338) | $2 |
| One tactile switch | spare from the LCSC order below | — |
| Micro-USB data cable | [Adafruit 592](https://www.adafruit.com/product/592) | $3 |

### Wire it

Pico pin numbers are printed on its underside. The 74HC165 has a notch at one
end: pin 1 is left of the notch, and pins count down that side and back up
the other.

| From | To |
|---|---|
| Pico pin 36 (3V3) | breadboard + rail |
| Pico pin 38 (GND) | breadboard − rail |
| Pico pin 4 (GP2) | 165 pin 2 (CLK) |
| Pico pin 6 (GP4) | 165 pin 9 (QH) |
| Pico pin 7 (GP5) | 165 pin 1 (SH/LD) |
| 165 pin 16 | + rail |
| 165 pins 8, 10 and 15 | − rail |
| 165 pins 12, 13, 14, 3, 4, 5, 6 | + rail (the inputs you are not using) |
| 165 pin 11 | one leg of the button, and a 10 kΩ resistor to the + rail |
| the button's other leg | − rail |
| NeoPixel 5V / + | Pico pin 40 (VBUS, 5 V) |
| NeoPixel GND / − | − rail |
| NeoPixel DIN / IN | 330 Ω resistor to Pico pin 21 (GP16) |

### Load the firmware

1. Download `phosphor-deck.uf2` from the latest
   [Phosphor release](https://github.com/joshjetson/phosphor/releases).
2. Hold the **BOOTSEL** button on the Pico and plug it into your computer.
   A drive called **RP2350** appears.
3. Drag `phosphor-deck.uf2` onto it. The drive disappears: that is the Pico
   restarting with the firmware.

### Test it

Start Phosphor (version 0.3.96 or later). Press your button: it is the
Deck's **PLAY**, so the song starts, and the NeoPixel — PLAY's light —
turns on. Press it again to stop. A line above Phosphor's bottom bar shows
the Deck has spoken.

If nothing happens, check the wiring against the table. Every row matters.

---

## Step 2 — Order the circuit board (JLCPCB)

All files are in [`deck-pcb/fab/`](deck-pcb/fab/). The board's own README has
the [JLCPCB walk-through with every option](deck-pcb/README.md#ordering-from-jlcpcb-step-by-step):
upload `gerbers.zip`, turn on **PCB Assembly**, choose **Standard** and
**Bottom side**, upload `jlc-bom.csv` and `jlc-cpl.csv`, and check the
part placement preview before you pay.

## Step 3 — Order the case plates (JLCPCB)

The case is two flat plates made the same way as a circuit board, just with
no electronics: the top plate is the front panel with every label printed
on it. On [JLCPCB's quote page](https://cart.jlcpcb.com/quote), order each
as its own board:

| Setting | Choose |
|---|---|
| File | `deck-pcb/fab/top-plate.zip` (then again for `bottom-plate.zip`) |
| Layers | 2 |
| Size | type 296 × 234 mm by hand (JLC can't measure a board with no copper) |
| Quantity | 5 (the minimum) |
| Thickness | 1.6 mm |
| Solder mask colour | **Black** |
| Silkscreen | **White** |
| Surface finish | HASL (cheapest; there is no copper to finish) |
| Mark on PCB | **Remove mark** |
| Remark | "Mechanical plate, no copper intended, edge routing only" |

Expect an email asking you to confirm a board with no copper. Say yes.
Would rather have acrylic or aluminium? `top-plate.dxf` and
`bottom-plate.dxf` are the same outlines for any laser-cutting service.

## Step 4 — Order the printed parts

Everything is in [`deck-pcb/parts3d/`](deck-pcb/parts3d/), and
`parts3d.csv` lists how many of each. Use [JLC3DP](https://jlc3dp.com/3d-printing-quote)
(the cheapest that prints both materials), or your own printer.

| What | Material | How many |
|---|---|---|
| Button caps (13 sizes, the count is in each file name) | translucent resin ("8001") | 61 |
| Pads | TPU 95A, white or translucent | 16 |
| Fader caps | resin, any colour | 8 |

**Print the three `fit-test-…` files first** and try them on the real switch,
sensor and fader when they arrive. Then order the rest.

## Step 5 — Order the hand-soldered parts

### LCSC ([lcsc.com](https://www.lcsc.com)) — can ship in the same box as the JLCPCB order

| Part | Number | Qty | About |
|---|---|---|---|
| Rotary encoder, Alps EC11E15244G1 | [C370970](https://www.lcsc.com/product-detail/C370970.html) | 11 | $24 |
| Tactile switch, XKB TC-FS66D-C-G (6 × 6 × 7 mm) | [C381007](https://www.lcsc.com/product-detail/C381007.html) | 72 | $6 |

### DigiKey ([digikey.com](https://www.digikey.com))

| Part | Number | Qty | About |
|---|---|---|---|
| Slide fader, Bourns PTA4543-2015DPB103 | [PTA4543-2015DPB103-ND](https://www.digikey.com/en/products/detail/bourns-inc/PTA4543-2015DPB103/3534245) | 8 | $17 |
| Spacer, M3 male-female, 15 mm | Würth 971150321 | 6 | $2 |
| Spacer, M3 female-female, 8 mm | Würth 970080321 | 6 | $3 |
| Screw, M3 × 6 mm pan head | [RM3X6MM 2701](https://www.digikey.com/en/products/detail/apm-hexseal/RM3X6MM-2701/612968) | 12 | $5 |
| Rubber feet | [3M SJ-5003](https://azcus.digikey.com/en/products/detail/3m/SJ-5003-BLACK/102573) | 1 sheet | $12 |

Make sure the fader ends in **DP**B103: other lever styles do not fit the
plate's slot.

### Interlink Electronics ([interlinkelectronics.com](https://www.interlinkelectronics.com/products/fsr-402-short))

| Part | Number | Qty | About |
|---|---|---|---|
| Pad sensor, FSR 402 Short **with solder tabs** | 34-00015 | 17 | $51 |

### Tayda Electronics ([taydaelectronics.com](https://www.taydaelectronics.com))

| Part | Qty | About |
|---|---|---|
| [Knob, rubber, 15 × 20 mm, 6 mm D shaft](https://www.taydaelectronics.com/rubber-black-knob-15x20mm-d-shaft-6x4-5mm.html) | 10 | $4 |
| [Fader cap A-5396](https://www.taydaelectronics.com/slider-control-black-color-knob.html) (only if you don't print them) | 8 | $3 |

### Odds and ends

| Part | Where | About |
|---|---|---|
| Right-angle micro-USB cable | [Adafruit 1318](https://www.adafruit.com/product/1318) | $5 |
| Two ¼" TRS extension cables, to cut for the pedal jacks | [Monoprice 35787](https://www.monoprice.com/product?p_id=35787) | $8 |

---

## Step 6 — Solder the board

The board arrives with the small parts on its underside already done. You
solder everything on top. Work from the lowest parts to the tallest, so the
board lies flat while you work.

1. **Buttons (61).** Push each switch into its four holes until it sits flat
   — they fit either way round, and both are right. Turn the board over, solder one leg, check
   the switch is still flat, then solder the other three. Snip nothing: the
   legs are short.
2. **Knobs (10 encoders).** Push in until flat; solder the five small pins
   and the two big mounting tabs.
3. **Faders (8).** Push in with the lever pointing up; solder the three pins
   and the mounting tabs.
4. **Pad sensors (16), gently.** Peel the backing off each sensor and stick
   the round disc down **centred inside the printed pad square**, with its
   two tabs pushed down into the two long slots. Solder the tabs from
   underneath, quickly (two seconds each): the sensor's plastic melts. Do not
   bend the tail sharply.
5. **Pedal wires.** Cut the two TRS cables leaving about 20 cm on each
   socket end. For the **sustain** socket solder the tip wire to J1 pin 1
   and the sleeve (the bare shield) to pin 4. For the **expression** socket:
   tip to pin 2, ring to pin 3, sleeve to pin 4. Solder straight into the
   holes; do not fit a pin header (it is too tall for the case).

## Step 7 — Firmware and a full test

Load `phosphor-deck.uf2` exactly as in step 1 (hold BOOTSEL on the board's
Pico while plugging in the USB cable, drag the file across). Then, in
Phosphor, try every control: each button does its job, each knob turns, each
fader moves a track's level, each pad plays, and the lights follow what
Phosphor is doing. A control that does nothing is almost always one joint:
look at it under a light and touch it up.

## Step 8 — Put the case together

The stack, bottom to top: **bottom plate → 15 mm spacers → circuit board →
8 mm spacers → top plate.**

1. Screw the six 15 mm spacers' threaded ends up through the board's six
   holes, and screw the six 8 mm spacers onto those threads from above.
2. Set the board on the bottom plate and screw up into the 15 mm spacers
   from underneath.
3. Put a printed cap on every button (each cap only fits its own opening).
4. Lower the top plate over everything, so every cap, knob shaft and fader
   lever comes up through its opening. Screw it down into the 8 mm spacers.
5. Fit the nut and washer that came with each knob onto its threaded collar
   and tighten gently: they hold the plate down.
6. Push the knobs, fader caps and pads on. Stick a rubber foot near each
   corner underneath.

Plug it in. That's your Deck.

---

## If you get stuck

- The board's own design notes: [`deck-pcb/README.md`](deck-pcb/README.md)
- The firmware: [`../firmware/README.md`](../firmware/README.md)
- How every control is wired: the [schematics page](https://claude.ai/artifact/MBqEaC5GCFRR43pibKT7Mb)
- Open an issue on GitHub with a photo of the problem.
