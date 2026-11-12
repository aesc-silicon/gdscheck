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

This first release covers the back end of line: li1 through met5, the vias, the MIM
capacitors, the pad and the metal density. The front end (wells, diffusion, poly,
licon, implants) is not yet checked.

======== ==========================================================================
Suite    Decks
======== ==========================================================================
main     ``beol`` and ``density``
beol     ``li1``, ``mcon``, ``met1`` … ``met5``, ``via`` … ``via4``, ``capm``,
         ``cap2m``, ``pad``
density  ``density``: each metal's density over ``prBoundary`` (235/4)
floating ``floating``: metal touching no via, opt-in as upstream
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
* KLayout's maximum widths ("at least ``v`` + 0.005") are ``max_width v`` on the 5 nm
  grid.
* Vias in the seal ring are the ring-shaped ones (``with_holes``) and have their own
  rules (``ct.1_a``, ``via.1a_a`` …).
* ``capm.2b`` is the space from a capm to a met3 plate it does not sit on
  (``gap_outside: met3``).
* Density is ``max_density``: KLayout asks for at least 40 % clear area (24 % on met5),
  which is at most 60 % (76 %) metal, drawing and fill together.


Differences from KLayout
------------------------

* KLayout leaves the met1 of five legacy cells out of ``791_m1.4`` by name; here the
  PDK waives ``791_m1.4`` in those cells, so their findings are reported as waived
  rather than dropped.
* ``m1.4a``, the looser enclosure those cells get instead, holds only inside them, and
  the engine cannot scope a rule to named cells; it is not checked.
* ``cap2m.2b_a`` repeats ``cap2m.2b`` word for word, and ``cap2m.3`` as upstream
  writes it measures met4 inside cap2m, the reverse of its description; neither is
  checked, and ``cap2m.3_a`` carries the enclosure.
* A notch inside a plate wider than 3 µm, between two of its own parts, is checked at
  the narrow space, not the wide one.
* Marker counts differ: a bar too narrow is marked on both walls, where KLayout marks
  one edge pair.
