.. SPDX-FileCopyrightText: 2026 aesc silicon
..
.. SPDX-License-Identifier: AGPL-3.0-or-later

Changelog
=========

``gdscheck`` is pre-1.0 and under active development. Each release lists its
user-visible changes: new checks, new PDKs, breaking deck/CLI changes and notable
correctness fixes. The commit history is the full record of what changed and why.

Unreleased
----------

PDKs
~~~~

* SKY130: the device rules on diffusion, tap, poly and their contacts read off the SRAM
  core (``areaid.ce``), as the KLayout deck's front-end rules do. The PDK's
  ``sky130_sram_*kbyte`` macros, whose bit cells are drawn to rules of their own,
  reported some 555 000 items each in ``device``, ``core`` and ``main`` and now pass. Magic's three values for the core's
  transistors (``poly.8``, ``difftap.2``, ``licon.11``) are the opt-in ``devcore`` deck.

v0.2.3 (2026-12-10)
-------------------

PDKs
~~~~

* New: SkyWater SKY130, variant A (``sky130A``), after the KLayout decks the PDK ships:
  the front end (wells, implants, diffusion, poly, licon) and the back end (li1 to met5,
  the vias, the MIM capacitors, the pad) of line, and the metal density; and after
  magic's decks, the device rules the KLayout deck lacks and the antenna ratios. Suites
  ``main``, ``core``, ``precheck``, ``feol``, ``beol``, ``density``, ``device``,
  ``antenna`` and the opt-in ``floating``, ``offgrid`` (the manufacturing grid and
  corner angles) and ``zeroarea``.

Checks
~~~~~~

* ``no_corner`` takes ``bend: convex`` or ``bend: concave`` to read one kind of corner
  only.
* A space's ``gap_outside`` layer is read in every tile the gap touches: a layer built
  per tile, such as a difference, is cut at the tile lines, and a gap on or across one
  was reported although it lay in the layer.
* A drawn layer may name ``cells:``: it is then its GDS layer's shapes drawn in placed
  instances of the matching cells, their subcells included, only - for a rule a foundry
  states for named library cells.
* ``antenna_ratio`` takes ``diode_bonus`` and ``diode_slope``: a diode on the net raises
  the limit, as SKY130 states it, rather than the gate area.
* A region's perimeter counts a wall that lies on a tile line: an antenna on a
  difference, such as poly over field, lost the wall where it ended on one.
* New check ``zero_area``: shapes drawn with no area, and paths whose points all
  coincide, which the merge never sees; with no layers it reads every layer.
* ``min_enclosure`` takes ``sides: corner``: no corner with both its walls short of the
  value right up to it, a contact enclosed "on 2 adjacent edges" as SKY130 states it.

v0.2.2 (2026-11-21)
-------------------

PDKs
~~~~

* New: GT3 (``gt3``), Georgia Tech's 3 nm GAAFET PDK, translated from its IC Validator
  runset. Where the runset stops, from V6 up, the decks read the tech LEF, as they do
  its cut spacings and 0.5 nm grid. Suites ``main``, ``feol`` and ``beol``.
* New: GT2N (``gt2n``), Georgia Tech's 2 nm nanosheet PDK with backside power delivery,
  as GT3 with its own values. Its tech LEF also covers the backside, which a
  ``backside`` suite checks from BV0 to BRDL.
* IHP SG13G2: the contacts of the npn13G2, npn13G2L and npn13G2V PCells are left to the
  device, as IHP's decks leave them (``Cnt.g``, ``CntB.b``, ``CntB.c``, ``CntB.g``,
  ``CntB.h1``, ``V1.a``), and ``CntB.b2`` no longer measures one ContBar against another
  (#62).
* GF180MCU: ``MIMTM.10`` (``MIM.10`` on variant A) reads the whole MIM bottom plate, the
  Metal4 (Metal2) touching FuseTop: a Via3 (Via1) on the plate past the top plate now
  fires, as the manual's "only through the higher via" asks. GF's own deck reads only
  the metal under FuseTop (#65).

Checks
~~~~~~

* A via array spacing on one axis (IHP's ``Cnt.b1`` and ``V1.b1`` to ``V4.b1``) fires
  only where a tight gap along a row meets a tight gap down a column, as IHP's deck
  reads it: staggered columns such as the cmomi PCell's are clean (#63).
* An enclosure no longer reads a tile's cut as the enclosed shape's wall where the shape
  steps across a tile line: GF180's ``PP.6`` / ``NP.6`` fired on a tap butted to a
  transistor's source at the origin (#64).

v0.2.1 (2026-11-09)
-------------------

PDKs
~~~~

* IHP SG13G2 and SG13CMOS5L: an ``sram`` deck that checks the rules ``main`` skips under
  the SRAM marker, at the values of IHP's own SRAM bit cells.
* New: ASAP7 (``asap7``), the 7 nm predictive FinFET PDK, after its design rule manual.
  Suites ``main``, ``feol``, ``beol``, and ``openroad``: ``main`` held to the tech LEF,
  what a design routed by OpenROAD on it should pass.
* IHP SG13G2: ``NBL.e`` and ``NBL.f`` read N+ / P+ Activ in PWell, as IHP's deck does:
  a PMOS or well tap in the hole of a drawn nBuLay ring no longer fires.
* IHP SG13G2: ``nSDB.e`` leaves the contacts of the Schottky diode and the npn alone
  (#53).
* IHP SG13CMOS5L: no nBuLay is generated inside a wide NWell - the process has none - so
  fillers near one (``AFil.d``, ``GFil.e``) no longer fire, and a ContBar stack is no
  longer read as a Schottky diode.
* IHP SG13CMOS5L: the SVaricap is recognised by ThickGateOx, as IHP's CMOS5L deck does
  (#55).

Breaking changes to PDKs and decks
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

* ``facing`` on an enclosure with ``sides: any`` or ``opposite``, or between edge
  layers, is refused instead of silently ignored; one pair of opposite sides on one axis
  is ``sides: all`` with ``facing``.

Checks
~~~~~~

* ``facing: x`` / ``facing: y`` on width, space, notch and enclosure: the walls facing
  across one axis alone, for a layer that states a rule per direction.
* ``facing: none`` on a space: the corner-to-corner gap of two regions with no walls
  facing at the gap, optionally gated by ``corner_cover``.
* ``sides: opposite`` on an enclosure: one pair of opposite sides at the value, with
  ``opposite_value`` for a smaller margin on the side opposite it.
* New: ``offtrack``, a region's centreline across one axis on a pitch from an offset -
  the routing-track rules of a one-way metal, and an exact gate or fin pitch.
* ``offgrid`` takes ``facing`` (one coordinate instead of both) and ``offset``.
* New: ``min_track_run`` and ``min_tip_stagger``, the run two wires on adjacent routing
  tracks share and the stagger of their tips on one side.
* New edge selectors ``with_length_multiple`` / ``without_length_multiple``; a bare
  ``with_length`` number now selects that exact length instead of nothing.
* The ``width`` gate of a space reads a line as wide only where it is wide both ways: a
  narrow wire's tip no longer counts as a wide line.
* A space between edge layers reports each offending pair, not only the nearest
  neighbour of each edge.
* An enclosure between edge layers measures along the whole of a long wall: at small
  tiles a violation far from the wall's middle was missed.
* ``inside_part`` / ``outside_part``: an edge piece on a region's wall is inside on every
  side, as KLayout reads it - it was inside on the left and bottom walls only (#44).

Performance
~~~~~~~~~~~

* A counted ``interacting`` / ``not_interacting`` (``min``/``max``) no longer asks a
  growing list, for every pair of pieces in a tile, whether the pair was met already:
  ASAP7's ``ACTIVE.S.2A`` chain on a 66 µm SHA-256 took eighteen minutes to build, and
  now takes under a second.
* Net extraction looks a via up among the conductor pieces filed in its cell rather than
  every piece of the tile: 73 s to half a second on the same design, whose 20 µm tiles
  hold thirty thousand pieces of M1.
* A space or enclosure between edge layers reads the edges within reach of each edge,
  not every edge of its tile.
* A spacing check finds a tile's pairs by a sweep rather than every shape against every
  other: an ASAP7 AES block (114 µm square) from 64 s to 28 s.

v0.2.0 (2026-10-05)
-------------------

First beta release.

PDKs
~~~~

* New: GlobalFoundries GF180MCU, variants A and D (``gf180mcuA``, ``gf180mcuD``).
* New: ICsprout 55nm (``icsprout55``), following the foundry's Calibre runset.
* IHP SG13G2 and SG13CMOS5L: every deck hardened rule by rule against IHP's
  KLayout deck, and IHP's recommended (``*R``) rules added as decks and a suite of
  their own.
* PDK-level cell waivers: a waived violation is still reported, marked as waived,
  but does not fail the run.

Command line
~~~~~~~~~~~~

* The exit status says the outcome: ``0`` pass, ``2`` violations, ``3`` incomplete
  (rules skipped for memory), ``1`` an error. A ``Status:`` line says the same.
* ``--memory SIZE`` (``GDSCHECK_MEMORY``) caps a run. Without it, the run plans within
  its cgroup's or the machine's memory, and says which rules it could not fit rather
  than being killed.
* ``gdscheck stats`` prints the shapes per layer and the memory plan of a run, and
  stops.
* ``--tile UM`` (``GDSCHECK_TILE_UM``) sets the merge cache's tile size.
* ``--pdk-path DIR`` (``GDSCHECK_PDK_PATH``) searches directories of PDKs before the
  embedded ones; ``gdscheck list-processes`` lists them all.

Breaking changes to PDKs and decks
~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~

* Derived layers are sentences: ``virtual_layers`` maps a name to its derivation
  (``ngate: nactive and tgate``), and ``edge_layers`` is folded into it. The list form
  with ``op``, ``mode`` and ``layers`` is no longer read.
* ``max_width`` measures the narrowest span by default.

Checks
~~~~~~

* New: ``count``, ``grow_round`` (a grow whose reach is round), density windows a
  ``step`` apart and over several layers, ``max_space`` with ``scope`` and ``within``,
  and abutment and ``over`` readings for space and enclosure.
* Every result is independent of the merge cache's tile size; the test suite runs at
  7 µm as well as the default 20 µm.
* Many correctness fixes, in particular around 45° geometry, enclosures read at
  corners and across tile lines, and nets joined by connectors.

Performance
~~~~~~~~~~~

* Large designs run in far less memory: a compact flattened layout, shared tiles,
  nets freed after the net-aware rules, and a merge cache sized to what is left.
