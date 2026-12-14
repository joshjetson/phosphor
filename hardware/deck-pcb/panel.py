"""The Phosphor Deck's panel: where every control sits, in millimetres.

One table for everything that has to agree about it: the controller board
(`generate.py`) puts each part under its control, and the case plates
(`plates.py`) cut each control's opening above it. The controls themselves,
and their order, come from `firmware/deck-layout.json`, Phosphor's own
control table.

Plain Python, no KiCad needed to import it.
"""
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

layout = json.load(open(os.path.join(ROOT, "firmware", "deck-layout.json")))
controls = layout["controls"]

# ── The panel, in millimetres (the design page's top view) ───────────────
# Each control: centre (x, y) and, for buttons, its cap's width and height.
panel = {}


def button(cid, x, y, w, h):
    panel[cid] = ("button", x + w / 2, y + h / 2, w, h)


for i, cid in enumerate(["Play", "Stop", "Rec", "Overdub", "Loop", "Click", "CountIn", "Tap"]):
    button(cid, 28 + (i % 4) * 15.5, 46 + (i // 4) * 17, 14, 11)
panel["Function"] = ("encoder", 107, 66, 0, 0)
for i, cid in enumerate(["FnTempo", "FnSwing", "FnGrid", "FnMaster", "FnLoop", "FnLast"]):
    button(cid, 120 + (i % 3) * 13, 54 + (i // 3) * 14, 12, 10)
panel["Navigate"] = ("encoder", 181, 58, 0, 0)
for i, cid in enumerate(["Lock", "Back", "Browse"]):
    button(cid, 198, 41 + i * 9.5, 28, 8)
button("Shift", 229, 41, 23, 8)
button("Menu", 229, 50.5, 23, 8)
button("Part", 229, 60, 23, 8)
for i, cid in enumerate(["Left", "Up", "Down", "Right"]):
    button(cid, 198 + i * 13.5, 69.5, 12, 8)
for i, cid in enumerate(["Undo", "Redo", "Copy", "Paste", "Delete", "Duplicate", "Save", "New"]):
    button(cid, 261 + (i % 4) * 13.5, 46 + (i // 4) * 17, 12.5, 11)
for n in range(8):
    x = 39 + n * 30
    panel[f"Knob({n})"] = ("encoder", x, 103, 0, 0)
    button(f"Action({n})", x - 11, 115, 22, 7)
    button(f"TrackButton({n})", x - 11, 128, 22, 8)
    # A PTA4543's body is 60 mm long, more than the 48 mm slot: centred at
    # 167 it clears the track buttons above and the pads below, and the
    # top plate's slot is 143-191 mm.
    panel[f"Fader({n})"] = ("fader", x, 167, 0, 0)
for n in range(16):
    x = 39 + (n % 8) * 30
    panel[f"Pad({n})"] = ("pad", x, 212 + (n // 8) * 32, 26, 28)
button("PagePrev", 269, 95, 21, 9)
button("PageNext", 292, 95, 21, 9)
button("MyPage", 269, 108, 44, 8)
for i, cid in enumerate(["ModeSelect", "ModeMute", "ModeSolo", "ModeArm"]):
    button(cid, 269 + (i % 2) * 23, 128 + (i // 2) * 11, 21, 9)
button("TrackBankPrev", 269, 154, 21, 9)
button("TrackBankNext", 292, 154, 21, 9)
button("PadsUp", 269, 200, 44, 10)
button("PadsDown", 269, 213, 44, 10)
button("StepsLow", 269, 232, 21, 10)
button("StepsHigh", 292, 232, 21, 10)
missing = [c["id"] for c in controls if c["id"] not in panel]
assert not missing, f"controls with no place on the panel: {missing}"

# The board: inside a 300 x 240 base whose corner is at (20, 30).
BOARD = (22.0, 34.0, 318.0, 268.0)

# Mounting holes, M3, through the board and both plates: the four corners,
# and two inside the right-hand section so the plates do not flex there.
MOUNTING_HOLES = [(26, 38), (314, 38), (26, 264), (314, 264), (264, 120), (264, 195)]
