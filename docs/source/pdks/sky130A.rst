.. SPDX-FileCopyrightText: 2026 aesc silicon
..
.. SPDX-License-Identifier: AGPL-3.0-or-later

SkyWater SKY130
===============


Overview
--------

``sky130A`` is SkyWater's open 130 nm process, variant A: local interconnect and five
metals, with the MIM capacitor options on met3 (``capm``) and met4 (``cap2m``). The
rules follow the KLayout decks the PDK ships, ``libs.tech/klayout/drc/sky130A_mr.drc``
and ``met_min_ca_density.lydrc``, and keep their rule ids. The device rules only
magic's deck (``libs.tech/magic/sky130A-drc.tech``) has follow it, under the rule
manual's ids in KLayout's spelling (``difftap.9`` for ``diff/tap.9``, ``nsdm.10b`` for
``nsd.10b``).

The decks cover every section of the KLayout deck (front and back end of line, the grid
and angle checks) and the metal density. Of magic's device rules, those on diffusion
and tap, those on the gates and the contacts beside them, those on the wells and
threshold implants, those on the contacts, and those on poly beside diffusion, the poly
resistors and butted junctions, the latch-up ones and those on the MIM capacitors,
photodiodes, varactors and RDL, the direction-dependent ones on butting taps,
source/drain direction and extended drain, those on metal attached to huge metal and
the edge angles are checked, and so are the antenna ratios, after magic's extraction deck
(``libs.tech/magic/sky130A-extract.tech``).

======== ==========================================================================
Suite    Decks
======== ==========================================================================
main     ``feol``, ``beol``, ``density``, ``device`` and ``antenna``
core     ``main`` but ``density`` and ``antenna``: a block not yet filled or wired
precheck ``feol`` and ``beol``, the PDK's KLayout precheck level
feol     ``dnwell``, ``nwell``, the implants and markers (``hvtp``, ``hvtr``,
         ``lvtn``, ``ncm``, ``pwde``, ``tunm``, ``ldntm``, ``rpm``, ``urpm``,
         ``npc``, ``nsdm``, ``psdm``, ``nsm``, ``rdl``, ``hvi``, ``hvntm``),
         ``difftap``, ``thkox``, ``poly``, ``licon``
beol     ``li1``, ``mcon``, ``met1`` … ``met5``, ``via`` … ``via4``, ``capm``,
         ``cap2m``, ``pad``
density  ``density``: each metal's density over ``prBoundary`` (235/4)
floating ``floating``: metal touching no via, opt-in as upstream
offgrid  ``offgrid``: the 5 nm grid and corner angles, opt-in as upstream
zeroarea ``zeroarea``: shapes drawn with no area on any layer, ``zeroarea.rb``'s,
         a separate script upstream
device   ``devdiff``: diffusion and tap by device type; ``devgate``: gates, and the
         contacts beside them, by device type; ``devwell``: wells and threshold
         implants by device type; ``devlicon``: contacts by device type;
         ``devpoly``: poly beside diffusion, the poly resistors and butted
         junctions; ``devlu``: latch-up; ``devmisc``: MIM capacitors,
         photodiodes, varactors and RDL; ``devdir``: butting taps, source/drain
         direction and extended drain; ``devmet``: metal attached to huge metal;
         ``devangle``: edge angles
antenna  ``antenna``: each layer's antenna ratio, with a diode's credit
======== ==========================================================================

One deck is in no suite: ``devcore``, magic's rules on the transistors of the SRAM core
(see *The SRAM core* below). Run it with ``--deck devcore``.


Reading the KLayout deck
------------------------

* A KLayout ``space`` is a ``min_space`` and a ``min_notch`` under the same id;
  ``isolated`` is ``min_space`` alone and ``separation`` a two-layer ``min_space``.
  ``enclosing`` is ``min_enclosure`` with ``metric: euclidian``.
* The enclosures KLayout requires on "2 adjacent edges" (``li.5``, ``m1.5``,
  ``via.5a``, ``m2.5``, ``via2.5``, ``via3.5``) are ``sides: corner``: a contact
  falls short only at a corner where both walls do, right up to it, as KLayout keeps
  only the short stretches meeting at a corner. A wire running on past one corner of a
  contact - the li and met1 of the standard cells - encloses that corner.
* The space to metal wider than 3 µm (``m1.3ab``, ``m2.3ab``, ``m3.3cd``, ``m4.5ab``)
  reads KLayout's own construction: the metal opened by 1.5 µm (``met1Huge`` …
  ``met4Huge``), and a two-layer space from it to the metal. A plate exactly 3 µm
  across is not wide; a wide plate's corners count, and so does a wall that a narrow
  wire attached to it cuts.
* Two different layers drawn edge to edge are a ``separation`` of nothing, which
  KLayout reports (``hvtr.2``, ``licon.13``, ``capm.5``, ``cap2m.5``:
  ``abutting: report``).
* "Across ``areaid:ce``" (``difftap.1``, ``nsdm.3``/``.4``, ``psdm.3``/``.4``) is a
  marker that touches the core marker and is not wholly inside it, where KLayout counts
  the core marker's own edge as outside it: a bar inside the core that ends on its edge
  is across it. The narrow parts are ``nsdm not (nsdm open 0.189)``, the gaps ``nsdm
  close 0.189 not nsdm``, kept where they touch the marker and are not inside it shrunk
  by a grid step; a corner-to-corner gap is a ``facing: none`` space near the marker.
* ``poly.3``, KLayout's projection space between the core's minimum-width poly lines,
  is two ``min_space`` entries, ``facing: x`` and ``facing: y``; ``nsdm.6a`` and
  ``psdm.6a``, its parallel-edge space, add the two ``min_notch`` ones.
* A layer that must not straddle another (``MR_lvtn.OVL.2``, ``MR_thkox.CON.1``) reads
  the straddling shape's edges inside the other, as KLayout does: one drawn against the
  other's edge from outside straddles it, one covering it whole does not.
* KLayout's maximum widths ("at least ``v`` + 0.005") are ``max_width v`` on the 5 nm
  grid.
* Vias in the seal ring are the ring-shaped ones (``with_holes``) and have their own
  rules (``ct.1_a``, ``via.1a_a`` …).
* ``capm.2b`` is the space from a capm to a met3 plate it does not sit on
  (``gap_outside: met3``).
* The grid and angle rules keep KLayout's names, one per layer (``nwell_OFFGRID``,
  ``nwell_angle``, ``ct_angle`` for mcon …). Its ``with_angle`` on a polygon layer reads
  the shape's corners, not its edges: ``x.3a`` (``0..45``) is a convex corner sharper
  than 45°, ``x.2`` (``0..90``) one sharper than a right angle, so a 45° chamfer on
  poly or a via passes. Both are ``no_corner`` with ``bend: convex``: the tip of a
  sharp notch is not flagged.
* Density is ``max_density``: KLayout asks for at least 40 % clear area (24 % on met5),
  which is at most 60 % (76 %) metal, drawing and fill together. KLayout reads the
  metal on every datatype but the label (5), 10 and the via (44); here that is every
  datatype the PDK defines on it: the drawing, pin (16), LEF obstruction (4), res
  (13), short (15), block (98) and fill-alt (99). A datatype the PDK does not define
  is not read.


Device types
------------

Magic reads a layout as device types (``libs.tech/magic/sky130A-cifin.tech``) and
checks its rules on them. The PDK's derived layers under "Devices" are those types, by
magic's names: ``nfet``, ``scpfethvt``, ``mvnfetesd``, ``var``, ``ndiff``, ``nsd`` …,
each a sentence on the drawn layers. Where magic would read one area as two types, the
one it paints last keeps it, so each sentence names what it gives way to.

* N+ diffusion in the n-well and p+ diffusion outside it are taps (``nsd``, ``psd``),
  drawn on ``diff`` or on ``tap``; diffusion with neither implant is p-diffusion.
* A layer magic's deck names with a star (``*ndiff``) includes the contacts on it; the
  layers here are drawn diffusion and include them as well.
* The ``hvi`` marker makes a type MV; ``areaid.en`` marks the extended-drain devices,
  whose poly over the drift region is gate too, and ``areaid.ed`` the ESD ones.

The SRAM core
-------------

The core marker (``areaid.ce``) covers the foundry's bit cells, which are drawn to rules
of their own that no public deck has. The KLayout deck reads its front-end rules off the
marker, and the device decks do the same: every rule of theirs on diffusion, tap, poly
and the contacts on them reads its device layers cut at the marker (``ndcPeri`` is ``ndc
not areaid.ce``, and so on). So the PDK's ``sky130_sram_*kbyte`` macros pass
``device``, ``core`` and ``main`` as they pass the KLayout deck. (The older
``sram_1rw1r_32_256_8_sky130`` next to them keeps 840 items of ``nsdm.10b`` and
``psdm.10b``: taps of 0.17 µm by 0.41 µm in its periphery, off the marker.)

* Only the layers a rule checks are cut. The layer that must enclose them (the
  diffusion round a contact, the poly past a gate), the walls a gate is measured to and
  the wells stay whole, so a device beside the core, on a diffusion or poly that runs on
  into it, is read as drawn.
* The device types themselves are not cut: under "Devices" they stay magic's, the
  core's ``nfetCore`` (magic's ``npd`` and ``npass``), ``ppu``, ``corenvar`` and
  ``corepvar`` among them, and the antenna rules read gates in the core as anywhere.
* The rules on wells, markers and metal (``nwell.4`` … ``nwell.8``, ``hvi.5``, the MIM,
  photodiode and RDL rules, ``devmet``, ``devangle``) are checked in the core too.
* Magic's deck gives the core's transistors three values of their own: ``poly.8``
  (0.11 µm of poly past a core gate), ``difftap.2`` (0.21 µm for a core nFET, 0.14 µm
  for the pull-up) and ``licon.11`` (0.04 µm from a contact to a core gate). They are
  the opt-in ``devcore`` deck. The OpenRAM dual-port cells do not meet two of them:
  a diffusion and a tap of theirs end under a gate (``poly.8``), and their contacts sit
  0.035 µm from the pass gates (``licon.11``).

``hardening/oracle-magic-sky130.sh`` runs magic in the container: ``drc`` lists the
rules its full deck reports, ``devices`` compares these layers with the types magic reads
a layout as.

Reading magic's deck
--------------------

* Magic's ``spacing … touching_illegal`` is ``abutting: report``; ``surround …
  absence_illegal`` is a ``min_enclosure``, which reports a shape not enclosed at all.
* ``difftap.11`` (a p-tap 0.13 from the n-well) and ``difftap.18`` (LV diffusion and
  the MV p-tap 0.43 from an MV n-well, one holding MV diffusion) hold inside the well
  too: magic reports a p-tap in an n-well, and LV diffusion in an MV one, so each is a
  space and a ``forbidden``.
* ``difftap.17`` leaves out extended-drain devices: a p-type one's drift region is a
  hole in its well.
* Magic's deck lists the transistors each rule applies to; the lists are kept as they
  are (``difftap.8`` names ``pfet``, ``scpfet`` and ``ppu`` but not ``pfethvt``;
  ``poly.7`` leaves out the LVT, HVT and MVT FETs).
* A gate's length and its transistor width are ``min_gate_length`` on the walls it
  shares with the poly and with the diffusion; ``poly.7`` and ``poly.8`` are
  enclosures of the gate that skip the walls flush with the enclosing layer.
* Magic reads a contact as licon under li.
* Magic's rules on a layer it builds for the check (``cifmaxwidth … 0``) are a
  ``forbidden`` on the same construction: ``nwell.4`` an n-well with no contacted
  n-tap; ``nwell.5a`` the band from 0.4 outside to 1.03 inside a deep n-well that no
  n-well covers; ``dnwell.5`` p-diffusion within 0.02 outside a deep n-well;
  ``tunm.6a`` and ``tunm.8`` a SONOS gate off the deep n-well or the cell boundary
  (``prBoundary``); ``hvi.5`` hvi within 0.7 of an LV n-well, away from where the two
  abut.
* Magic's ``surround … directional`` (``licon.5c``, ``.7``, ``.8a``) is a
  ``min_enclosure`` with ``sides: corner``, as the KLayout ids are: magic passes a
  contact whose poly runs on past one corner.
* Magic's ``spacing … corner_ok`` (``poly.4``, ``poly.5``) lets the two layers meet
  corner to corner at a gate: sides facing across x and y are a ``min_space`` with
  ``facing``, corners one with ``facing: none`` whose gap may not lie at a gate.
* Magic's butted-junction rules (``nsd.5a/b``, ``psd.5a/b``, here ``nsdm.5a/b`` and
  ``psdm.5a/b``) look 0.125 µm past each diffusion edge that faces neither the other
  side of the junction nor its own: a step at the junction must sit 0.125 µm past it.
  Here that is the other side within 0.125 µm, square, off the strip straight across.
* Magic rebuilds a precision resistor's rpm from the poly (0.2 µm past it, gaps under
  1.24 µm closed) and keeps n-diffusion, unrelated poly and MV n-devices off it:
  ``rpm.6``, ``rpm.7`` and ``rpm.9`` (magic's ``rpm.3 + rpm.6`` …).
* Latch-up (``LU.2``, ``LU.2.1``, ``LU.3``): every n-diffusion (p-diffusion) lies within
  15 µm of the centre of a p-tap (n-tap) contact. As magic does, the 15 µm is grown
  in steps that stay out of the n-wells (in them, for an n-tap; in the deep n-well's
  p-well, for ``LU.2.1``), 0.84 µm (1.27 µm) at a time, so the reach does not cross a
  well ring.
* Magic reads a via2 (via3) grown by its metal enclosure, 0.04 µm (0.06 µm), and
  keeps it ``capm.8 - via2.4`` (``cap2m.8 - via3.4``) from the MIM capacitor: here
  that is 0.14 µm from the drawn via, square.
* ``varac.7`` names the LV and MV varactors only, as magic's deck does; ``varac.5``
  the high-Vt one too (see below).
* Magic's ``edge4way`` rules look a distance from an edge between two types into one
  of them, and accept what lies past it only if it is of a third. Here each is a
  ``min_space`` or a ``forbidden`` on the types the edge joins:

  - ``difftap.4`` (``difftap.16`` MV): a tap butting a diffusion is at least 0.29 µm
    (0.7 µm) deep from the junction, a ``forbidden`` on the tap within that of it,
    off the strip straight across;
  - ``difftap.5``: a tap between two diffusions of the other implant is 0.4 µm wide,
    a space between the diffusions across a gap off their own implant;
  - ``poly.6``: a tap butting a diffusion is 0.3 µm from a gate of the other type on
    it, a space from the butted tap across a gap off the gate's diffusion; a tap off
    the diffusion has no butting edge and no rule, however near a gate's corner; ``lvtn.3b``: 0.415 µm between an
    LVT FET and another FET, across a gap with no other diffusion in it;
  - ``denmos.1``/``depmos.1``: the gate of an extended-drain transistor is 1.055 µm
    (1.05 µm) long from its source to the drift region, across x or y;
    ``denmos.6``/``depmos.6``: 2.51 µm (2.11 µm) from its drain to its source
    diffusion, across a gap through the drift region and gate;
  - ``denmos.2``: the drift region is 5 µm across.

  ``lvtn.10`` (magic's ``surround`` of the MV varactor by the n-well) is a plain
  enclosure.
* ``met1.3a``, ``met2.3a``, ``met3.3c`` and ``met4.5a``: magic's ``m1_large_halo``
  is the metal within 0.28 µm (0.4 µm on met3 and met4) of the huge metal, more
  than 3 µm wide, off it; its pieces are that far apart. The KLayout deck's
  ``m1.3ab`` … ``m4.5ab`` measure from the huge metal only, so two fingers out of a
  plate are checked here. Magic's wide spacing (``met1.3b`` …) is the KLayout deck's
  ``m1.3ab`` …, its ``via2.4a`` the KLayout deck's ``via2.5``.
* The angle rules are read twice, as each tool reads them by default. Magic checks
  them always: ``devangle`` (in ``main``) flags every edge of diffusion, tap, poly and
  li off 90° (45° allowed on li in the SRAM core), and of the metals off 45°, under
  magic's ids ``x.2`` and ``x.3a``. It reports the chamfered poly of ``rf_npn_11v0``
  and the 45° diffusion of the 20 V ESD nFETs, as magic does. The KLayout deck checks
  them only with ``offgrid``, which the opt-in deck of that name follows: it flags the
  convex corners an edge off the allowed angles makes, and allows 45° li everywhere and
  45° diffusion and tap under areaid.en and uhvi.
* An MV n-well (``nwell.8``) is one holding MV diffusion. Its 2 µm space holds inside
  one well as well, as a notch.

Antenna ratios
--------------

The ``antenna`` deck is magic's ``partial`` model: each layer on its own (not summed up
the stack), on the net as it is once that layer is made, over the area of the gates on
that net. The ids are the rule manual's under ``ant.``: ``ant.poly.1``,
``ant.licon.1``, ``ant.li.1``, ``ant.mcon.1``, ``ant.met1.1`` … ``ant.met5.1``,
``ant.via.1`` … ``ant.via4.1``. Values are magic's:

============== ===================== ===== ====== ======
Layer          Measured              Ratio Bonus  Slope
============== ===================== ===== ====== ======
poly on field  sidewall, 0.18 µm     50
licon          area                  3
li1            sidewall, 0.10 µm     75           450
mcon, via      area                  3            18
met1 … met3    sidewall, 0.36, 0.36, 400   2200   400
               0.845 µm
via2 … via4    area                  6            36
met4, met5     sidewall, 0.845, 1.26 400   2200   400
============== ===================== ===== ====== ======

On a net with diffusion or tap beside no gate on it at that layer (a protection diode,
or a driver's source or drain), the limit is ratio + bonus + slope times the diode's
area in µm². A tap counts as a diode, as magic counts it.

Where it departs from the rule manual, it follows magic: the manual asks 6 and 36 of
via, and its met5 is 1.2 µm thick; it does not check a net tied to a p-tap outside the
n-well (``ar.1``), which magic checks as any other.

Differences from magic
----------------------

* Magic does not report ``difftap.11`` for a p-tap outside the well, however close:
  here it is a space of 0.13 µm.
* The PDK's magic views of the 20 V RF devices and of ``sky130_ef_io__corner_pad``
  replace their diffusion with an obstruction type that magic does not check: these
  are fixed-layout devices with no public rules of their own. Here those cells are
  waived for the device rules by name; their 20 V drains sit in narrow drift wells
  that ``difftap.17`` and ``.19`` would otherwise report. Three of them draw no n-well
  ring on their deep n-well, which magic reports as ``nwell.5a`` too; they are waived
  for it as well. Magic reads the 45° npn as other types as well.
* Magic's deck has no exception for the SRAM core: its rules name the core's
  transistors next to the periphery's, at the periphery's values but for three. Read
  that way the OpenRAM cells as drawn in GDS break them throughout (contacts on 0.14 µm
  and 0.21 µm diffusion, n-diffusion 0.32 µm from the well …). Here the device decks
  read off ``areaid.ce``, see *The SRAM core*.
* Where a diffusion ends under a gate, magic reports ``difftap.2`` (its width rule
  looks from that end into the gate); here the gate has no two walls on the diffusion
  to measure across, and it is ``poly.8`` that reports it, as magic does too.
* Magic's ``poly.8`` also reports a corner where a core gate runs from a tap onto a
  diffusion, with the poly well past both: the OpenRAM cells draw that.
* Magic's GDS reader keeps no drawn hvi, so it never reports ``hvi.5``; here it is
  checked on the drawn hvi.
* Magic paints n-well under an extended-drain pFET's gate, 0.685 µm past it, which
  narrows the drift region's hole in the well: it reports ``nwell.8`` in the 16 V pFET,
  where the hole as drawn is 2.57 µm across.
* Magic's ``licon.16`` cannot fire: the taps it looks for a contact from include the
  taps themselves. Here it is the manual's rule for taps, off the core and outside
  uhvi: a tap with no licon. The manual's source diffusions are not checked, as
  telling a source from a drain takes the netlist.
* Magic reads the contacts of the HVT and LVT pd2nw diodes as an other diode type than
  the diffusion round them, and reports ``licon.5a`` on every one; here they are
  enclosed.
* Magic's ``varac.5`` leaves the high-Vt varactor out of the layer it checks; here
  the n-well encloses every varactor's poly by 0.15 µm. The PDK's ``cap_var_hvt`` is
  short of it as ``cap_var_lvt`` is.
* Magic reads no drawn NPC (it writes its own around every poly contact) and the
  KLayout deck has no ``licon.15``; here it is the manual's rule, NPC 0.1 µm round a
  poly contact off the SRAM core (``areaid.ce``).
* Magic's ``var.2`` measures the varactor together with the poly past it: with the
  usual 0.2 µm of poly, it reports a varactor narrower than 0.8 µm. Here it is the
  manual's width of the varactor, 1 µm.
* Magic's ``denmos/depmos.2`` looks from the space beside an extended-drain gate's
  poly end, past the source, and reports it however wide the drift region: every
  device drawn for the fixtures has it. Here it is the drift region's width. No cell
  of the PDK's libraries draws an extended-drain device (areaid.en), so these rules
  are checked against the fixtures only.
* Magic reports no ``ant.poly.1`` and no ``ant.licon.1``, however far over. It reads
  li and metal sidewalls a little longer than drawn, by the contacts on them: its li
  limit falls about 0.5 % short of the drawn ratio, its met1 limit 0.06 %. It reads
  mcon about 0.3 % over the drawn limit and via about 2 % under it.
* Magic counts a rule's markers per edge fragment; here a pair or a shape is one marker.

Differences from KLayout
------------------------

* KLayout leaves the met1 of five legacy cells out of ``791_m1.4`` by name; here the
  PDK waives ``791_m1.4`` in those cells, so their findings are reported as waived
  rather than dropped.
* KLayout leaves the nwell of the SRAM macros and of two IO cells out of ``nwell.6``; here
  ``nwell.6`` is waived in those cells.
* ``zeroarea.rb`` counts each cell's zero-area shapes once, in every cell of the
  library; ``zero_area_shape`` reports each where it is placed under the top cell.
* ``m1.4a_a`` subtracts the met1 of the legacy cells from itself and cannot fire; it is
  not checked. ``m1.4a``, the looser enclosure those cells get instead, reads the met1
  drawn in them (``met1.cell6``), as KLayout does.
* ``cap2m.2b_a`` repeats ``cap2m.2b`` word for word, and ``cap2m.3`` as upstream
  writes it measures met4 inside cap2m, the reverse of its description; neither is
  checked, and ``cap2m.3_a`` carries the enclosure.
* A capm drawn against the edge of a met3 it does not sit on is a ``capm.3`` enclosure
  of nothing to KLayout; here a capm that does not overlap a met3 is not measured
  against it.
* A corner-to-corner nsdm or psdm gap outside the core marker, within 0.38 µm of it but
  not touching it, is reported as ``nsdm.4``/``psdm.4`` as well as ``.1``.
* Where a sharp tip of one shape touches another shape at a single point, KLayout reads
  the two as one polygon and measures the corner there across both; here the tip is
  still a sharp corner (``*_angle``).
* A notch inside a plate wider than 3 µm, between two of its own parts, is checked at
  the narrow space, not the wide one.
* Marker counts differ: a bar too narrow is marked on both walls, where KLayout marks
  one edge pair.
