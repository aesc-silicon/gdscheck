# SPDX-FileCopyrightText: 2026 aesc silicon
#
# SPDX-License-Identifier: AGPL-3.0-or-later
#
# The `devices` half of oracle-magic-sky130.sh, run by klayout:
#   klayout -b -r oracle-magic-sky130.py -rd gds=... -rd top=... -rd work=... -rd pdk=...
# Writes <work>/out/cmp.gds, the top cell flattened with magic's types (from
# <work>/out/flat.mag) on layers 1000+, and <work>/pdk/sky130A, the PDK with those
# layers and the `devcmp` deck.

import os
import re
import shutil

import pya

# Our device layer -> magic's types, where they differ.  Magic paints a contact over
# its diffusion, so a diffusion is its own type and its contacts'.
TYPES = {
    "nfetCore": "npass npd",
    "mvnnfet": "mvnnfet nnfet",
    "ndiff": "ndiff ndc",
    "pdiff": "pdiff pdc",
    "nsd": "nsd nsc",
    "psd": "psd psc",
    "ndiode": "ndiode ndiodelvt ndic ndilvtc",
    "pdiode": "pdiode pdiodelvt pdiodehvt pdic pdilvtc pdihvtc",
    "mvndiff": "mvndiff mvndc",
    "mvpdiff": "mvpdiff mvpdc",
    "mvnsd": "mvnsd mvnsc",
    "mvpsd": "mvpsd mvpsc",
    "mvndiode": "mvndiode nndiode mvndic nndic",
    "mvpdiode": "mvpdiode mvpdic",
    "polyPlain": "poly pc",
    "ndic": "ndic ndilvtc",
    "pdic": "pdic pdilvtc pdihvtc",
    "mvndic": "mvndic nndic",
}
# Steps on the way, not types.
HELPERS = {"gate", "nGateLv", "pGateLv", "nGateMv", "pGateMv", "varGate", "edGate"}


def aliases(tech):
    """Every name of every type in the techfile -> the name magic saves it under."""
    canon, inside = {}, False
    for line in open(tech):
        s = line.split("#")[0].strip()
        if s == "types":
            inside = True
        elif inside and s == "end":
            break
        elif inside and s:
            names = s.split()[1].split(",")
            for n in names:
                canon[n] = names[0]
    return canon


canon = aliases(os.path.join(work, "tech", "sky130A.tech"))
types = sorted(set(canon.values()))

ly = pya.Layout()
ly.read(gds)
cell = ly.cell(top)
cell.flatten(True)
scale, cur = 0.01, None
for line in open(os.path.join(work, "out", "flat.mag")):
    if line.startswith("magscale"):
        a, b = map(int, line.split()[1:3])
        scale = 0.01 * a / b
    m = re.match(r"<< (\S+) >>", line)
    if m:
        cur = canon.get(m.group(1))
    elif line.startswith("rect") and cur:
        x1, y1, x2, y2 = (int(v) * scale for v in line.split()[1:5])
        cell.shapes(ly.layer(1000 + types.index(cur), 0)).insert(pya.DBox(x1, y1, x2, y2))
opt = pya.SaveLayoutOptions()
opt.add_cell(cell.cell_index())
ly.write(os.path.join(work, "out", "cmp.gds"), opt)

dst = os.path.join(work, "pdk", "sky130A")
shutil.rmtree(dst, ignore_errors=True)
shutil.copytree(pdk, dst)
yml = open(os.path.join(dst, "pdk.yml")).read()
section = yml.split("# ---- Devices", 1)[1].split("  # Magic's groups", 1)[0]
ours = [m for m in re.findall(r"^  (\w+):", section, re.M) if m not in HELPERS]
unions = "".join(
    f"  mgU_{l}: " + " or ".join(f"mg_{canon[t]}" for t in TYPES.get(l, l).split()) + "\n"
    for l in ours
)
layers = "".join(
    f"  - name: mg_{t}\n    gds_layer: {1000 + i}\n    gds_datatype: 0\n"
    for i, t in enumerate(types)
)
yml = yml.replace("\nlayers:\n", "\n" + unions + "\nlayers:\n" + layers, 1)
yml = yml.replace(
    "\ndecks:\n",
    "\ndecks:\n  - name: devcmp\n    path: decks/devcmp.yml\n    description: against magic\n",
    1,
)
open(os.path.join(dst, "pdk.yml"), "w").write(yml)
with open(os.path.join(dst, "decks", "devcmp.yml"), "w") as f:
    f.write("rules:\n")
    for l in ours:
        for kind, a, b in (("extra", l, f"mgU_{l}"), ("missing", f"mgU_{l}", l)):
            f.write(
                f"  - id: {l}.{kind}\n    check: forbidden\n    layers: [{a}, {b}]\n"
                "    value: 0.0\n    params:\n      op: uncovered\n"
            )
