#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 aesc silicon
#
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# SKY130 through magic, the PDK's other DRC: its deck has the device rules the
# KLayout deck lacks, and its GDS reader is what those rules call a device.
#
#   hardening/oracle-magic-sky130.sh drc     <layout.gds[.gz]> [topcell]
#   hardening/oracle-magic-sky130.sh devices <layout.gds[.gz]> [topcell]
#   hardening/oracle-magic-sky130.sh antenna <layout.gds[.gz]> [topcell]
#
# `drc` prints one line per message magic's full DRC (`drc(full)`) gives: the count,
# then the message, whose rule id is in parentheses.  `devices` compares gdscheck's
# device layers (pdk.yml, "Devices") with the device types magic reads the layout as:
# the top cell flattened, magic's types written next to it as layers 1000+, and a
# deck asking, per device layer, for what gdscheck has and magic has not
# (`<layer>.extra`) and the reverse (`<layer>.missing`).  It prints the rules that fired.
# `antenna` extracts the top cell flattened and prints what `antennacheck` says, as the
# PDK's check_antenna.py runs it.
#
# Known differences in `devices`, all magic's:
# - Its contact types are licon under li, and fill the gap between two licons closer
#   than 0.17: a `missing` contact where no licon is drawn is that fill, an `extra` one
#   in a cell whose li stops short of the licon is the first.
# - It reads markers per cell: a marker in a parent does not reach a device in a child.
#   Flatten such a layout before asking.
# - Cells drawing obstruction layers (22/24, 33/24: the 20 V RF devices) and 45°
#   devices (the npn) come back as other types.
#
# The container's magic (8.3.669) is older than the techfile asks for (8.3.693); the
# techfile is used from a copy without the `requires` line.
#
# Environment:
#   PDK        the ciel sky130 checkout (default: the newest ~/.ciel/ciel/sky130/versions/*)
#   IMAGE      container image (default: localhost/dnltz/elements:v2.8)
#   GDSCHECK   binary (default: target/release/gdscheck)
#   KEEP       a directory to keep the work in (magic's .mag, the comparison layout)

set -euo pipefail

mode=${1:?usage: $0 drc|devices|antenna <layout.gds> [topcell]}
gds=$(readlink -f "${2:?layout}")
top=${3:-}
here=$(cd "$(dirname "$0")" && pwd)
repo=$(dirname "$here")
PDK=${PDK:-$(ls -d ~/.ciel/ciel/sky130/versions/*/ | tail -1)}
PDK=${PDK%/}
IMAGE=${IMAGE:-localhost/dnltz/elements:v2.8}
GDSCHECK=${GDSCHECK:-$repo/target/release/gdscheck}
work=${KEEP:-$(mktemp -d)}
mkdir -p "$work/tech" "$work/out"
[ -n "${KEEP:-}" ] || trap 'rm -rf "$work"' EXIT

mag=$PDK/sky130A/libs.tech/magic
cp "$mag"/*.tech "$mag"/*.tcl "$work/tech/"
sed -i '/^ *requires /d' "$work/tech/sky130A.tech"
sed -e 's|^tech load .*|tech load /work/tech/sky130A.tech|' \
    -e 's|^source .*sky130A.tcl|source /work/tech/sky130A.tcl|' \
    "$mag/sky130A.magicrc" > "$work/tech/magicrc"

# The first top cell that is not magic's own empty `(UNNAMED)`; DRC checks the area
# under the box, so the box reaches past the cell.
cat > "$work/load.tcl" <<'EOF'
drc on
gds read $env(GDS)
set top $env(TOP)
if {$top eq ""} {
    foreach c [cellname list top] { if {$c ne "(UNNAMED)"} { set top $c; break } }
}
load $top
EOF
cat "$work/load.tcl" - > "$work/drc.tcl" <<'EOF'
drc style drc(full)
select top cell
box grow c 2um
drc check
drc catchup
foreach {why boxes} [drc listall why] { puts "R\t[llength $boxes]\t$why" }
quit -noprompt
EOF
cat "$work/load.tcl" - > "$work/dump.tcl" <<'EOF'
puts "TOP\t$top"
flatten ORACLEFLAT
load ORACLEFLAT
save /work/out/flat.mag
quit -noprompt
EOF

cat "$work/load.tcl" - > "$work/antenna.tcl" <<'EOF'
flatten ORACLEFLAT
load ORACLEFLAT
select top cell
expand
cd /work/out
extract do local
extract no all
extract all
antennacheck
set n [feedback count]
puts "FEEDBACK\t$n"
for {set i 1} {$i <= $n} {incr i} {
    feedback find $i
    puts "A\t[feedback why]\t[box values]"
}
quit -noprompt
EOF

magic() {
    podman run --rm -v "$PDK":/pdk:ro -v "$work":/work -v "$(dirname "$gds")":/in:ro \
        -e PDK_ROOT=/pdk -e TOP="$top" -e GDS="/in/$(basename "$gds")" -w /tmp "$IMAGE" \
        magic -dnull -noconsole -rcfile /work/tech/magicrc "/work/$1" 2>&1
}

case $mode in
drc)
    magic drc.tcl | grep "^R	" | cut -f2- | sort -t'	' -k2
    ;;
antenna)
    magic antenna.tcl
    ;;
devices)
    top=$(magic dump.tcl | sed -n 's/^TOP\t//p')
    klayout -b -r "$here/oracle-magic-sky130.py" -rd gds="$gds" -rd top="$top" \
        -rd work="$work" -rd pdk="$repo/pdks/sky130A"
    "$GDSCHECK" run --memory 64G -p "$work/pdk/sky130A/pdk.yml" -d devcmp -t "$top" \
        -i "$work/out/cmp.gds" -r "$work/out/cmp.lyrdb" > "$work/out/run.txt" 2>&1 || true
    grep -E '^\s+\[' "$work/out/run.txt" | sed -E 's/^\s+\[(\S+)\]\s+([0-9]+).*/\1 \2/' || true
    tail -n1 "$work/out/run.txt"
    ;;
*)
    echo "usage: $0 drc|devices|antenna <layout.gds> [topcell]" >&2
    exit 2
    ;;
esac
