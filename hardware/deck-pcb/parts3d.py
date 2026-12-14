"""The Phosphor Deck's printed parts: a cap for every button and a pad for
every pad sensor, as STL files any 3D printer or print service can make.

    python3 hardware/deck-pcb/parts3d.py      (plain Python, no KiCad)

Writes `parts3d/`: one STL per distinct cap size, named with how many to
print, a pad STL, a fit-test file to print first, and `parts3d.csv` listing
it all.

The stack these are sized for, in millimetres above the controller board's
top surface (see `plates.py` for the openings they pass through):

    0       the board
    7.0     top of a 6 x 6 x 7 mm tactile switch (XKB TC-FS66D-C-G)
    8.0     underside of the top plate, on 8 mm spacers
    9.6     top of the 1.6 mm top plate
    12.6    top of a button cap, 3 mm proud of the plate
    13.6    top of a pad, 4 mm proud of the plate

A cap rests on its switch with a thin flange under the plate, 0.4 mm short
of touching it, so it cannot fall out and is never pressed by the plate. A
flange only reaches out where the neighbouring caps leave room, so on the
tightly packed buttons it is on two sides only. Print caps in translucent
white (PETG or resin) so the light under them shows through.

A fader cap pushes onto a fader's lever, which stands 15 mm off the board
(5.4 mm above the plate). Its slot takes the lever's 4.0 mm shoulder along
the travel; Bourns does not publish the lever's thickness, so the slot
across is 1.5 mm, which is snug on a 1.2 mm blade — try the fit test.

A pad is printed in TPU, a flexible plastic: a nub underneath presses the
force sensor on the board, a flange stops it lifting out, and the top is
what you hit. The nub's height is the one number most worth checking
against your own sensors — print the fit test first.
"""
import collections
import csv
import math
import os
import struct

from panel import panel

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "parts3d")

# The stack.
SWITCH_TOP = 7.0
PLATE_UNDER = 8.0
PLATE_TOP = 9.6
CAP_PROUD = 3.0
PAD_PROUD = 4.0
FSR_TOP = 0.5
FLANGE_T = 0.6
FLANGE_GAP = PLATE_UNDER - SWITCH_TOP - FLANGE_T  # 0.4 under the plate

# The same allowances `plates.py` cuts the openings with.
CAP_SHRINK = 1.0
CAP_CLEAR = 0.6
FLANGE_MAX = 1.5
FLANGE_MIN = 0.8        # less than this holds nothing past the opening's edge
PAD_SHRINK = 0.4
PAD_FLANGE = 1.0
PAD_NUB_D = 10.0
LEVER_TOP = 15.0
FADER_CAP = (9.0, 14.0, 9.0)       # across the travel, along it, tall
FADER_SLOT = (1.5, 4.2, 5.0)       # across, along, deep
FADER_GAP = 1.0                    # between the cap and the plate


# ── A tiny mesh writer: stacked prisms, which is all these parts are ──────
def prism(outline, z0, z1):
    """Triangles of a closed prism over a convex outline (counter-clockwise)."""
    tris = []
    n = len(outline)
    for i in range(1, n - 1):
        a, b, c = outline[0], outline[i], outline[i + 1]
        tris.append(((a[0], a[1], z1), (b[0], b[1], z1), (c[0], c[1], z1)))
        tris.append(((a[0], a[1], z0), (c[0], c[1], z0), (b[0], b[1], z0)))
    for i in range(n):
        (x0, y0), (x1, y1) = outline[i], outline[(i + 1) % n]
        tris.append(((x0, y0, z0), (x1, y1, z0), (x1, y1, z1)))
        tris.append(((x0, y0, z0), (x1, y1, z1), (x0, y0, z1)))
    return tris


def box(w, h):
    return [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]


def disc(d, sides=48):
    return [(d / 2 * math.cos(2 * math.pi * i / sides), d / 2 * math.sin(2 * math.pi * i / sides)) for i in range(sides)]


def write_stl(path, tris):
    with open(path, "wb") as f:
        f.write(b"Phosphor Deck printed part".ljust(80, b" "))
        f.write(struct.pack("<I", len(tris)))
        for a, b, c in tris:
            ux, uy, uz = (b[i] - a[i] for i in range(3))
            vx, vy, vz = (c[i] - a[i] for i in range(3))
            nx, ny, nz = uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx
            length = math.sqrt(nx * nx + ny * ny + nz * nz) or 1.0
            f.write(struct.pack("<3f", nx / length, ny / length, nz / length))
            for p in (a, b, c):
                f.write(struct.pack("<3f", *p))
            f.write(b"\0\0")


# ── Caps ─────────────────────────────────────────────────────────────────
def cap_rects():
    out = {}
    for cid, (kind, x, y, w, h) in panel.items():
        if kind == "button":
            cw, ch = w - CAP_SHRINK, h - CAP_SHRINK
            out[cid] = (x - cw / 2, y - ch / 2, x + cw / 2, y + ch / 2)
    return out


def flange_room(cid, rects):
    """How far a cap's flange can reach out (x, y) before it meets its
    neighbours' flanges, half the gap either way, or 0 where that is too
    little to hold anything."""
    x0, y0, x1, y1 = rects[cid]
    gx = gy = 99.0
    for other, (a0, b0, a1, b1) in rects.items():
        if other == cid:
            continue
        if b0 < y1 and b1 > y0:  # side by side
            gx = min(gx, a0 - x1 if a0 >= x1 else x0 - a1 if a1 <= x0 else 0.0)
        if a0 < x1 and a1 > x0:  # one above the other
            gy = min(gy, b0 - y1 if b0 >= y1 else y0 - b1 if b1 <= y0 else 0.0)

    def reach(gap):
        r = min(FLANGE_MAX, gap / 2 - 0.2)
        return r if r >= FLANGE_MIN else 0.0

    return reach(gx), reach(gy)


def cap(cw, ch, fx, fy):
    height = PLATE_TOP + CAP_PROUD - SWITCH_TOP
    tris = prism(box(cw + 2 * fx, ch + 2 * fy), 0.0, FLANGE_T)
    tris += prism(box(cw, ch), FLANGE_T, height)
    return tris


# ── Pads ─────────────────────────────────────────────────────────────────
def pad(w, h):
    pw, ph = w - PAD_SHRINK, h - PAD_SHRINK
    flange_z = PLATE_UNDER - FLANGE_GAP - FLANGE_T
    nub = flange_z - FSR_TOP
    tris = prism(disc(PAD_NUB_D), 0.0, nub)
    tris += prism(box(pw + 2 * PAD_FLANGE, ph + 2 * PAD_FLANGE), nub, nub + FLANGE_T)
    tris += prism(box(pw, ph), nub + FLANGE_T, PLATE_TOP + PAD_PROUD - FSR_TOP)
    return tris


# ── Fader caps ───────────────────────────────────────────────────────────
def fader_cap():
    """A block with a blind slot up into it from below, built as the four
    walls round the slot and the solid roof above it."""
    w, l, h = FADER_CAP
    sw, sl, depth = FADER_SLOT
    assert PLATE_TOP + FADER_GAP + depth <= LEVER_TOP + 1.0, "the slot is deeper than the lever is tall"
    tris = []
    side = (w - sw) / 2
    end = (l - sl) / 2
    for cx, cy, bw, bl in [
        (-(sw + side) / 2, 0.0, side, l),      # the long walls
        ((sw + side) / 2, 0.0, side, l),
        (0.0, -(sl + end) / 2, sw, end),       # the short walls between them
        (0.0, (sl + end) / 2, sw, end),
    ]:
        tris += [tuple((x + cx, y + cy, z) for x, y, z in t) for t in prism(box(bw, bl), 0.0, depth)]
    tris += prism(box(w, l), depth, h)
    return tris


def main():
    os.makedirs(OUT, exist_ok=True)
    rects = cap_rects()
    kinds = collections.Counter()
    for cid, (x0, y0, x1, y1) in rects.items():
        fx, fy = (round(v, 1) for v in flange_room(cid, rects))
        kinds[(round(x1 - x0, 2), round(y1 - y0, 2), fx, fy)] += 1
    rows = []
    for (cw, ch, fx, fy), count in sorted(kinds.items()):
        # The flange is part of the name: two caps the same size can differ
        # in which sides it reaches out on.
        name = f"cap-{cw:g}x{ch:g}-lip-{fx:.1f}x{fy:.1f}-print-{count}.stl"
        write_stl(os.path.join(OUT, name), cap(cw, ch, fx, fy))
        rows.append((name, count, f"button cap {cw:g} x {ch:g} mm", "PETG or resin, translucent white"))
    pads = [p for p in panel.values() if p[0] == "pad"]
    _, _, _, w, h = pads[0]
    assert all(p[3:] == (w, h) for p in pads), "the pads are not all one size"
    write_stl(os.path.join(OUT, f"pad-print-{len(pads)}.stl"), pad(w, h))
    rows.append((f"pad-print-{len(pads)}.stl", len(pads), f"pad {w - PAD_SHRINK:g} x {h - PAD_SHRINK:g} mm", "TPU 95A, natural or white"))
    faders = sum(1 for p in panel.values() if p[0] == "fader")
    write_stl(os.path.join(OUT, f"fader-cap-print-{faders}.stl"), fader_cap())
    rows.append((f"fader-cap-print-{faders}.stl", faders, "fader cap (or buy Tayda A-5396)", "PETG or resin, any colour"))
    # The fit test: one of the most common cap and one pad, to check against
    # the real switches, sensors and plate before printing ninety parts.
    (cw, ch, fx, fy), _ = kinds.most_common(1)[0]
    write_stl(os.path.join(OUT, "fit-test-cap.stl"), cap(cw, ch, fx, fy))
    write_stl(os.path.join(OUT, "fit-test-pad.stl"), pad(w, h))
    write_stl(os.path.join(OUT, "fit-test-fader-cap.stl"), fader_cap())
    rows.insert(0, ("fit-test-cap.stl, fit-test-pad.stl, fit-test-fader-cap.stl", 1, "print these first and try them", "as below"))
    with open(os.path.join(OUT, "parts3d.csv"), "w", newline="") as f:
        out = csv.writer(f)
        out.writerow(["File", "How many", "What", "Material"])
        out.writerows(rows)
    for r in rows:
        print(f"{r[1]:>3}  {r[0]}")


if __name__ == "__main__":
    main()
