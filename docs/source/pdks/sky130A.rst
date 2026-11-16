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
and ``met_min_ca_density.lydrc``, and keep their rule ids.

The decks cover every section of the KLayout deck (front and back end of line, the grid
and angle checks) and the metal density.
The device rules only magic's deck (``magic/sky130A-drc.tech``) has, and the antenna
rules, are not yet checked.

======== ==========================================================================
Suite    Decks
======== ==========================================================================
main     ``feol``, ``beol`` and ``density``
feol     ``dnwell``, ``nwell``, the implants and markers (``hvtp``, ``hvtr``,
         ``lvtn``, ``ncm``, ``pwde``, ``tunm``, ``ldntm``, ``rpm``, ``urpm``,
         ``npc``, ``nsdm``, ``psdm``, ``nsm``, ``rdl``, ``hvi``, ``hvntm``),
         ``difftap``, ``thkox``, ``poly``, ``licon``
beol     ``li1``, ``mcon``, ``met1`` … ``met5``, ``via`` … ``via4``, ``capm``,
         ``cap2m``, ``pad``
density  ``density``: each metal's density over ``prBoundary`` (235/4)
floating ``floating``: metal touching no via, opt-in as upstream
offgrid  ``offgrid``: the 5 nm grid and corner angles, opt-in as upstream
======== ==========================================================================


Reading the KLayout deck
------------------------

* A KLayout ``space`` is a ``min_space`` and a ``min_notch`` under the same id;
  ``isolated`` is ``min_space`` alone and ``separation`` a two-layer ``min_space``.
  ``enclosing`` is ``min_enclosure`` with ``metric: euclidian``.
* The enclosures KLayout requires on "2 adjacent edges" (``li.5``, ``m1.5``,
  ``via.5a``, ``m2.5``, ``via2.5``, ``via3.5``) are ``sides: opposite``: a
  rectangle's walls are covered by two adjacent ones exactly when one of each opposite
  pair is.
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
  which is at most 60 % (76 %) metal, drawing and fill together.


Differences from KLayout
------------------------

* KLayout leaves the met1 of five legacy cells out of ``791_m1.4`` by name; here the
  PDK waives ``791_m1.4`` in those cells, so their findings are reported as waived
  rather than dropped.
* KLayout leaves the nwell of the SRAM macros and of two IO cells out of ``nwell.6``; here
  ``nwell.6`` is waived in those cells.
* ``m1.4a``, the looser enclosure those cells get instead, holds only inside them, and
  the engine cannot scope a rule to named cells; it is not checked.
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
