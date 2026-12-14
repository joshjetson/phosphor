#!/bin/sh
# Make the case: the top and bottom plates as files for a board house (or a
# laser cutter), and the printed caps and pads. Run after route.sh, from
# anywhere:
#
#   KICAD=/Applications/KiCad/KiCad.app ./plates.sh
#
# Writes fab/top-plate.zip and fab/bottom-plate.zip (send each to a board
# house as its own order), fab/top-plate.dxf and fab/bottom-plate.dxf (the
# same outlines, for laser cutting), and parts3d/ (STL files to print).
set -eu
cd "$(dirname "$0")"
KICAD=${KICAD:-/Applications/KiCad/KiCad.app}
PY="$KICAD/Contents/Frameworks/Python.framework/Versions/Current/bin/python3"
CLI="$KICAD/Contents/MacOS/kicad-cli"

"$PY" plates.py
for plate in top-plate bottom-plate; do
    rm -rf "fab/$plate" "fab/$plate.dxf"
    mkdir -p "fab/$plate"
    "$CLI" pcb export gerbers --layers F.Silkscreen,B.Silkscreen,F.Mask,B.Mask,Edge.Cuts \
        -o "fab/$plate/" "$plate.kicad_pcb"
    "$CLI" pcb export drill --format excellon -o "fab/$plate/" "$plate.kicad_pcb"
    (cd "fab/$plate" && rm -f "../$plate.zip" && zip -q "../$plate.zip" ./*)
    rm -rf "fab/$plate"
    "$CLI" pcb export dxf --mode-single --layers Edge.Cuts --output-units mm -o "fab/$plate.dxf" "$plate.kicad_pcb"
done
python3 parts3d.py
echo "== plates in fab/, printed parts in parts3d/"
