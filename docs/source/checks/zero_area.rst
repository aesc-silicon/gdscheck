.. SPDX-FileCopyrightText: 2026 aesc silicon
..
.. SPDX-License-Identifier: AGPL-3.0-or-later

zero_area
=========

No shape may be drawn with no area: a polygon or box whose vertices enclose nothing, a
path of no width, or a path whose points all coincide. Such a shape draws nothing on
the mask, but a stream reader or a mask tool may choke on it, and it usually marks a
generator bug.

Semantics
---------

Read on the shapes as drawn, before any merge, which never sees them: the flattener
records them, on every layer, when a rule asks. A polygon's area is its signed area,
so one that doubles back on itself to enclose nothing is caught too.


Layers
------

Any number, drawn; none reads every layer in the stream, the PDK's or not.


Parameters
----------

None; ``value`` is unused.


Violation markers
-----------------

One point marker per shape, at its first vertex, placed.


KLayout equivalent
------------------

None built in; SKY130's ``zeroarea.rb`` walks ``each_shape`` for ``shape.area == 0``
and for paths whose points all coincide.


Example
-------

.. code-block:: yaml

    - id: zero_area
      check: zero_area
      layers: []
      value: 0.0
