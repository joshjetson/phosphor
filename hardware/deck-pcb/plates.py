"""The Phosphor Deck's case plates: a top plate and a bottom plate, as
KiCad boards a board house makes like any other.

Run with KiCad's own Python, after the controller board exists:

    <KiCad.app>/Contents/Frameworks/Python.framework/Versions/Current/bin/python3 \
        hardware/deck-pcb/plates.py

The case is a sandwich: bottom plate, 15 mm spacers, the controller board,
8 mm spacers, top plate, all on the board's six M3 holes. Ordered as
circuit boards with no copper — black solder mask, white printing — the top
plate is the front panel, labels and all, and needs no tools to make. The
same openings are written as a DXF for anyone who would rather have it
laser-cut from acrylic or aluminium.

Every opening is cut from the shared panel table (`panel.py`), so the plate
cannot disagree with the board under it:

* a button's cap is its panel size less 1 mm, and its opening 0.6 mm
  larger than the cap, so a printed cap moves freely without rattling;
* a knob's threaded collar (M7) passes through a 7.5 mm hole and its nut
  holds the plate down;
* a fader's lever runs in a 2.2 mm slot from 143 to 191 mm;
* a pad's opening is its panel size plus 0.6 mm;
* a light that sits outside its button's cap (the narrow transport
  buttons) gets a 2.5 mm hole of its own, found from the board itself.

The heights the plates are spaced at are in `parts3d.py`, which makes the
caps and pads that fit these openings.
"""
import os

import pcbnew

from panel import BOARD, MOUNTING_HOLES, controls, panel

HERE = os.path.dirname(os.path.abspath(__file__))
MM = 1_000_000

CAP_SHRINK = 1.0      # a cap is its panel size less this
CAP_CLEAR = 0.6       # an opening is its cap (or pad) plus this
KNOB_HOLE = 7.5       # M7 collar
LIGHT_HOLE = 2.5
FADER_SLOT = (143.0, 191.0, 2.2)  # from, to, width
SCREW_HOLE = 3.2      # M3


def mm(v):
    return int(round(v * MM))


def vec(x, y):
    return pcbnew.VECTOR2I(mm(x), mm(y))


def cap_size(cid):
    _, _, _, w, h = panel[cid]
    return w - CAP_SHRINK, h - CAP_SHRINK


def new_board():
    board = pcbnew.CreateEmptyBoard()
    board.SetCopperLayerCount(2)
    return board


def edge(board, shape):
    shape.SetLayer(pcbnew.Edge_Cuts)
    shape.SetWidth(mm(0.1))
    board.Add(shape)


def rect(board, x0, y0, x1, y1):
    s = pcbnew.PCB_SHAPE(board)
    s.SetShape(pcbnew.SHAPE_T_RECT)
    s.SetStart(vec(x0, y0))
    s.SetEnd(vec(x1, y1))
    edge(board, s)


def circle(board, x, y, d):
    s = pcbnew.PCB_SHAPE(board)
    s.SetShape(pcbnew.SHAPE_T_CIRCLE)
    s.SetCenter(vec(x, y))
    s.SetEnd(vec(x + d / 2, y))
    edge(board, s)


def text(board, words, x, y, size=1.6, layer=pcbnew.F_SilkS):
    t = pcbnew.PCB_TEXT(board)
    t.SetText(words)
    t.SetPosition(vec(x, y))
    t.SetTextSize(pcbnew.VECTOR2I(mm(size), mm(size)))
    t.SetTextThickness(mm(size * 0.15))
    t.SetLayer(layer)
    board.Add(t)


def outline(board):
    x0, y0, x1, y1 = BOARD
    rect(board, x0, y0, x1, y1)
    for hx, hy in MOUNTING_HOLES:
        circle(board, hx, hy, SCREW_HOLE)


def openings():
    """Every cut in the top plate, as ("rect", x0, y0, x1, y1) or
    ("circle", x, y, d), with the label to print beside it."""
    cuts = []
    label = {c["id"]: c.get("label", c["id"]) for c in controls}
    for cid, (kind, x, y, w, h) in panel.items():
        if kind == "button":
            cw, ch = cap_size(cid)
            hw, hh = (cw + CAP_CLEAR) / 2, (ch + CAP_CLEAR) / 2
            cuts.append((("rect", x - hw, y - hh, x + hw, y + hh), cid, label.get(cid, cid)))
        elif kind == "encoder":
            cuts.append((("circle", x, y, KNOB_HOLE), cid, label.get(cid, cid)))
        elif kind == "fader":
            y0, y1, sw = FADER_SLOT
            cuts.append((("rect", x - sw / 2, y0, x + sw / 2, y1), cid, label.get(cid, cid)))
        elif kind == "pad":
            hw, hh = (w + CAP_CLEAR) / 2, (h + CAP_CLEAR) / 2
            cuts.append((("rect", x - hw, y - hh, x + hw, y + hh), cid, label.get(cid, cid)))
    return cuts


def light_holes(deck):
    """The lights that sit outside every cap and pad opening: they need a
    hole of their own to be seen."""
    boxes = [c for c, _, _ in openings() if c[0] == "rect"]
    holes = []
    for fp in deck.GetFootprints():
        if not fp.GetReference().startswith("D") or fp.GetValue() != "SK6812MINI-E":
            continue
        p = fp.GetPosition()
        x, y = p.x / MM, p.y / MM
        inside = any(x0 <= x <= x1 and y0 <= y <= y1 for _, x0, y0, x1, y1 in boxes)
        if not inside:
            holes.append((x, y))
    return holes


LABEL = 1.3  # text height on the top plate, mm
SMALL_LABEL = 0.9


def text_box(words, x, y, size):
    """Roughly the area KiCad's font covers for `words` centred at (x, y)."""
    half_w = len(words) * size * 0.42
    return (x - half_w, y - size * 0.6, x + half_w, y + size * 0.6)


def clashes(box, taken):
    x0, y0, x1, y1 = box
    bx0, by0, bx1, by1 = BOARD
    if x0 < bx0 + 1 or x1 > bx1 - 1 or y0 < by0 + 1 or y1 > by1 - 1:
        return True
    return any(x0 < t1 and x1 > t0 and y0 < u1 and y1 > u0 for t0, u0, t1, u1 in taken)


def top_plate(deck):
    """The front panel, and the controls whose labels found no room on it."""
    board = new_board()
    outline(board)
    cuts = openings()
    lights = light_holes(deck)
    # Everything printing must keep clear of: every opening, a little grown.
    taken = []
    for cut, _, _ in cuts:
        if cut[0] == "rect":
            _, x0, y0, x1, y1 = cut
            taken.append((x0 - 0.3, y0 - 0.3, x1 + 0.3, y1 + 0.3))
        else:
            _, x, y, d = cut
            taken.append((x - d / 2 - 0.3, y - d / 2 - 0.3, x + d / 2 + 0.3, y + d / 2 + 0.3))
    for x, y in lights:
        r = LIGHT_HOLE / 2 + 0.3
        taken.append((x - r, y - r, x + r, y + r))

    unlabelled = []
    for cut, cid, words in cuts:
        if cut[0] == "rect":
            _, x0, y0, x1, y1 = cut
            rect(board, x0, y0, x1, y1)
            cx = (x0 + x1) / 2
            spots = [(cx, y1 + 1.3), (cx, y0 - 1.3)]
        else:
            _, x, y, d = cut
            circle(board, x, y, d)
            spots = [(x, y + d / 2 + 2.4), (x, y - d / 2 - 2.4)]
        # Below the control first, then above: the first spot that clears
        # every opening, light and label already placed.
        # A smaller size, nearer the edge, before giving up — the tightly
        # stacked buttons have about a millimetre and a half between them —
        # and last, just beyond a light dot that sits where a label would.
        below, above = spots
        tries = [(*below, LABEL), (*above, LABEL),
                 (below[0], below[1] - 0.4, SMALL_LABEL), (above[0], above[1] + 0.4, SMALL_LABEL),
                 (above[0], above[1] - 3.8, LABEL)]
        for sx, sy, size in tries:
            box = text_box(words, sx, sy, size)
            if not clashes(box, taken):
                text(board, words, sx, sy, size=size)
                taken.append(box)
                break
        else:
            unlabelled.append(cid)
    for x, y in lights:
        circle(board, x, y, LIGHT_HOLE)
    x0, y0, x1, y1 = BOARD
    title = "PHOSPHOR DECK"
    tx, ty = x1 - 26, y1 - 6
    if not clashes(text_box(title, tx, ty, 2.6), taken):
        text(board, title, tx, ty, size=2.6)
    return board, unlabelled


def bottom_plate():
    board = new_board()
    outline(board)
    x0, y0, x1, y1 = BOARD
    text(board, "Phosphor Deck · rev A · stick a rubber foot in each corner", (x0 + x1) / 2, (y0 + y1) / 2, size=2.5,
         layer=pcbnew.B_SilkS)
    return board


def main():
    deck = pcbnew.LoadBoard(os.path.join(HERE, "deck.kicad_pcb"))
    top, unlabelled = top_plate(deck)
    bottom = bottom_plate()
    pcbnew.SaveBoard(os.path.join(HERE, "top-plate.kicad_pcb"), top)
    pcbnew.SaveBoard(os.path.join(HERE, "bottom-plate.kicad_pcb"), bottom)
    print(f"top plate: {len(openings())} openings, {len(light_holes(deck))} light holes")
    if unlabelled:
        print("no room for a printed label (label the cap instead): " + ", ".join(unlabelled))


if __name__ == "__main__":
    main()
