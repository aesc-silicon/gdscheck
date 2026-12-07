// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The enclosure scan as the checks drive it: every region of the enclosed layer owned by
//! the tile holding its centroid, tested once against the enclosing regions there, its
//! margin read as facing edge pairs on the integer outlines and the verdict taken per
//! [`Sides`].  A minimum and a maximum are one scan with the comparison turned round;
//! what differs beyond that is said where it differs.
//!
//! An inner wall lying exactly on the outer contour - a **coincident** pair - is either a
//! genuinely flush margin of nothing or the cut a boolean left when the enclosed layer was
//! intersected with the enclosing one.  The geometry cannot tell the two apart, and
//! neither can KLayout: its rules pick per flag (`consider_intersecting_edges`,
//! `without_distance(0)`), which `skip_coincident` (pair-level) and `skip_clipped`
//! (region-level, "surrounded entirely by") mirror.

use super::Kind;
use crate::geom::*;
use crate::layout::FlatLayout;
use crate::merge::{Core, IntPoint, MergedPoly, SharedCache, TileMap, merged_centroid_dbu};
use crate::pdk::RuleDefinition;
use crate::violation::Violation;
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::HashMap;

/// What one tile scans: the tile, the enclosed shapes with their regions, and whether
/// each shape is whole (put together from its pieces) or one tile's piece of it.
type Job<'a> = ((i32, i32), Shapes<'a>, bool);

/// Enclosed shapes with their regions: one tile's core pieces as their indices in the
/// tile's list, or shapes put together from their pieces.
enum Shapes<'a> {
    Indexed(&'a [(usize, usize)]),
    Owned(Assembled<'a>),
}

/// Shapes put together from their pieces, or borrowed where one piece is the shape,
/// each with its region.
type Assembled<'a> = Vec<Shape<'a>>;

/// One such shape with its region.
type Shape<'a> = (Cow<'a, MergedPoly>, usize);

impl<'a> Shapes<'a> {
    /// Each shape with its region and, for a tile's piece, its index in the tile.
    fn iter(
        &'a self,
        polys: &'a [MergedPoly],
    ) -> Box<dyn Iterator<Item = (&'a MergedPoly, usize, Option<usize>)> + 'a> {
        match self {
            Shapes::Indexed(ps) => Box::new(ps.iter().map(move |&(i, r)| (&polys[i], r, Some(i)))),
            Shapes::Owned(v) => Box::new(v.iter().map(|(m, r)| (&**m, *r, None))),
        }
    }
}

/// One tile's core pieces of the enclosed layer: each as its index in the tile's list,
/// with its region.
type TilePieces = ((i32, i32), Vec<(usize, usize)>);

/// What one tile reports: the enclosed region, the wall the margin was read on, the
/// margin, the tile, and the report itself.
type Report = (
    usize,
    Option<Seg>,
    Option<(i128, i128)>,
    (i32, i32),
    Violation,
);

/// Which metric an enclosure rule measures its margin in.
///
/// KLayout's own default is euclidian, and most of GF180's enclosure rules ask for it
/// explicitly; `projection` restricts the measurement to facing parallel runs. The two
/// agree on orthogonal geometry and part company at any corner that is not square.
fn euclidian(rule: &RuleDefinition, name: &str) -> Option<bool> {
    match super::super::params::mode(rule, name, "metric") {
        Ok(None) | Ok(Some("projection")) => Some(false),
        Ok(Some("euclidian")) => Some(true),
        Ok(Some(other)) => {
            eprintln!(
                "[{}] {name}: metric can only be `projection` or `euclidian`, not `{other}`",
                rule.id
            );
            None
        }
        Err(super::super::params::NotAWord) => None,
    }
}

/// The enclosing layer over an enclosed shape that reaches past the zone this tile's
/// copy is exact in, assembled from the cores the shape's box grown by the value
/// touches; `None` when the tile's own copy covers it.  A copy is exact out to its halo
/// and no further, and an enclosed shape can be longer than that - a row of abutting
/// cells' Activ merges into one bar - so the tile's copy of the enclosing layer ended
/// short of the bar's far end, and NW.c reported the bar not enclosed at all.
fn outer_over(
    map_a: &TileMap,
    tile: i64,
    halo: i64,
    core: &Core,
    bm: &MergedPoly,
    value_dbu: i64,
    within: bool,
) -> Option<Vec<MergedPoly>> {
    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
    for p in &bm.outer {
        x0 = x0.min(p.x as i64);
        y0 = y0.min(p.y as i64);
        x1 = x1.max(p.x as i64);
        y1 = y1.max(p.y as i64);
    }
    let g = value_dbu + 1;
    let bx = (x0 - g, y0 - g, x1 + g, y1 + g);
    if bx.0 >= core.x0 - halo
        && bx.1 >= core.y0 - halo
        && bx.2 <= core.x1 + halo
        && bx.3 <= core.y1 + halo
    {
        return None;
    }
    // A piece cut to its tile's zone measures nothing past its box, and the layer
    // within the box is all it needs; a whole shape is read out to the cores' edges,
    // so a maximum sees no wall the box cut.
    Some(if within {
        crate::merge::assemble_within(map_a, tile as i32, bx)
    } else {
        crate::merge::assemble_over(map_a, tile as i32, bx)
    })
}

/// The squared length of the stretch a report is on, in µm².
fn edge_len2(v: &Violation) -> f64 {
    match v.geometry {
        crate::violation::ViolationGeometry::Edge { x1, y1, x2, y2 } => {
            (x2 - x1).powi(2) + (y2 - y1).powi(2)
        }
        _ => 0.0,
    }
}

/// Whether two margins, each the square of a ratio, are one margin.
fn same((an, ad): (i128, i128), (bn, bd): (i128, i128)) -> bool {
    an * bd == bn * ad
}

/// Whether the stretch `a` is longer than `b`.
fn longer(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    let len2 = |(x1, y1, x2, y2): (f64, f64, f64, f64)| (x2 - x1).powi(2) + (y2 - y1).powi(2);
    len2(a) > len2(b)
}

/// The extent of two projected stretches on the same line. Closest-approach
/// segments at an angle are not stretches of that wall and must not be joined.
fn joined_stretch(
    a: (f64, f64, f64, f64),
    b: (f64, f64, f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let (dx, dy) = (a.2 - a.0, a.3 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return None;
    }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for (x, y) in [(b.0, b.1), (b.2, b.3)] {
        if ((x - a.0) * dy - (y - a.1) * dx).abs() > 1e-6 * len2.sqrt() {
            return None;
        }
        let t = ((x - a.0) * dx + (y - a.1) * dy) / len2;
        lo = lo.min(t);
        hi = hi.max(t);
    }
    Some((a.0 + lo * dx, a.1 + lo * dy, a.0 + hi * dx, a.1 + hi * dy))
}

/// The walls of one enclosed shape with the margin read on each: a shape has a few,
/// and a map per contact was an allocation per contact.
struct Walls(Vec<(Seg, Read)>);

impl Walls {
    fn new() -> Walls {
        Walls(Vec::new())
    }

    /// What a pair is filed under: the inner wall it was read along, or - for a
    /// closest approach read at an angle - the corner it was read at, as a wall of
    /// no length.  A wall keeps one margin along it and one at each of its corners; a
    /// via in a diamond is four corners, not one wall's worst corner.
    fn key(p: &crate::geom::MarginPair) -> Seg {
        let c = (p.edge.0.round() as i64, p.edge.1.round() as i64);
        if p.oblique && (c == p.wall.0 || c == p.wall.1) {
            (c, c)
        } else {
            // Along the wall, or a closest approach from an outer corner to the
            // wall's interior: the wall's own margin either way.
            p.wall
        }
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn get(&self, w: &Seg) -> Option<&Read> {
        self.0.iter().find(|(s, _)| s == w).map(|(_, r)| r)
    }

    /// The read on `w`, set to `m` when the wall is new.  The caller keeps the worse
    /// of the two on the wall; at the same margin the longer stretch stays, so a
    /// corner on the outer contour does not stand for a wall lying along it.
    fn entry(&mut self, w: Seg, m: Read) -> &mut Read {
        match self.0.iter().position(|(s, _)| *s == w) {
            Some(i) => &mut self.0[i].1,
            None => {
                self.0.push((w, m));
                &mut self.0.last_mut().expect("pushed").1
            }
        }
    }
}

/// Whether a point (DBU) lies inside the layer's merged geometry, tested against the
/// bucket of the tile that *contains the point* - where that bucket's union is complete
/// by construction (every polygon covering a point inside `tile + halo` has a bounding
/// box intersecting the bucket).  This is the enclosure engine's "wall reality check":
/// a facing pair measured in a *neighbouring* tile's bucket can see a fake wall where
/// the outer union was truncated at that bucket's halo (a partial-union seam); probing
/// just beyond the wall in the probe's own tile exposes it - if the probe is still
/// inside the layer, the wall does not exist in the true merge and the pair is dropped.
fn point_in_layer_at_own_tile(
    map: &TileMap,
    boxes: &Boxes,
    tile_dbu: i64,
    (px, py): (f64, f64),
) -> bool {
    let (tx, ty) = (
        (px / tile_dbu as f64).floor() as i32,
        (py / tile_dbu as f64).floor() as i32,
    );
    let (Some(polys), Some((bs, grid))) = (map.get(&(tx, ty)), boxes.get(&(tx, ty))) else {
        return false;
    };
    // A probe is cast only against the polygons whose box holds it, found in the
    // tile's grid: a contact's probe against every plate of metal in the tile was
    // most of an enclosure rule, and against every box of a dense active layer still
    // half of one.
    grid.at(px.round() as i32, py.round() as i32)
        .iter()
        .any(|&i| {
            let (x0, y0, x1, y1) = bs[i as usize];
            px >= x0 as f64
                && px <= x1 as f64
                && py >= y0 as f64
                && py <= y1 as f64
                && crate::merge::point_in_merged(px, py, &polys[i as usize])
        })
}

/// The bounding box of every polygon of every tile, and the tile's grid over them.
type Boxes = HashMap<(i32, i32), (Vec<(i32, i32, i32, i32)>, crate::merge::CellGrid)>;

fn boxes_of(map: &TileMap, tile_dbu: i64) -> Boxes {
    map.par_iter()
        .map(|(k, polys)| {
            let boxes: Vec<_> = polys.iter().map(crate::merge::poly_bbox).collect();
            let (x0, y0) = (
                (k.0 as i64 * tile_dbu) as i32,
                (k.1 as i64 * tile_dbu) as i32,
            );
            let grid = crate::merge::CellGrid::new(x0, y0, tile_dbu as i32, &boxes);
            (*k, (boxes, grid))
        })
        .collect()
}

/// Whether a point (DBU) lies inside a region or on its boundary.
fn inside_or_on(m: &MergedPoly, o: &Outline, (px, py): (f64, f64)) -> bool {
    crate::merge::point_in_merged(px, py, m)
        || o.segs().iter().any(|&((ax, ay), (bx, by))| {
            point_to_segment_dist(px, py, ax as f64, ay as f64, bx as f64, by as f64) <= 0.5
        })
}

/// Which sides of an enclosed shape have to make the margin.
///
/// All four read the same per-side numbers and differ only in the verdict, which is why
/// they are one check rather than four.  `Adjacent` needs a second threshold and knows
/// which side borders which, so it is the one genuine extension of the family.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sides {
    /// Every side (the worst side ≥ value).  The default.
    All,
    /// At least one side (the best side ≥ value) — a wire endcap.
    Any,
    /// At least one pair of opposite sides, both ≥ value — a via on a wire, flush along
    /// it and enclosed at its two ends, or the other way round.
    Opposite,
    /// A side below `trigger` forces the sides bordering it to reach `value`.
    Adjacent,
    /// No corner with both its walls short of `value` right up to it - "of 2 adjacent
    /// edges", as SKY130's KLayout deck reads `li.5`: a wire running on past one corner
    /// of a via leaves that corner enclosed.
    Corner,
    /// Only the side facing a *line end* of the enclosing layer: the cap across the tip
    /// of a track narrower than `max_width` and at least `min_length` long.
    ///
    /// This is the one mode whose condition comes from the enclosing layer's own shape
    /// rather than from the enclosure margins, because that is what the rule is about: a
    /// narrow line's tip pulls back during processing, so metal that merely reaches the
    /// via on paper may not reach it on silicon. The sidewalls are governed by the
    /// ordinary rule.
    LineEnd,
}

impl Sides {
    /// The `sides` a rule names; `None` if it names one that does not exist, which the
    /// rule has said and refuses to run on.
    pub fn of(rule: &RuleDefinition, name: &str) -> Option<Self> {
        match super::super::params::mode(rule, name, "sides") {
            Ok(None) | Ok(Some("all")) => Some(Sides::All),
            Ok(Some("any")) => Some(Sides::Any),
            Ok(Some("opposite")) => Some(Sides::Opposite),
            Ok(Some("adjacent")) => Some(Sides::Adjacent),
            Ok(Some("corner")) => Some(Sides::Corner),
            Ok(Some("line_end")) => Some(Sides::LineEnd),
            Ok(Some(other)) => {
                eprintln!(
                    "[{}] {name}: sides can only be `all`, `any`, `opposite`, `adjacent`, \
                     `corner` or `line_end`, not `{other}`",
                    rule.id
                );
                None
            }
            Err(super::super::params::NotAWord) => None,
        }
    }
}

/// A distance param in DBU, on the grid.
fn dbu(rule: &RuleDefinition, key: &str, dbu_to_um: f64) -> Option<i64> {
    rule.num(key).map(|um| on_grid(um / dbu_to_um, f64::round))
}

/// A margin squared as `num / den`, and the stretch of the inner wall it was read on.
type Read = ((i128, i128), (f64, f64, f64, f64));

/// A margin as `num / den` squared, ranked as a float: which of two is larger is never
/// a close call on real geometry, and the comparison against the bound is exact.
fn larger(a: (i128, i128), b: (i128, i128)) -> bool {
    a.0 as f64 / a.1 as f64 > b.0 as f64 / b.1 as f64
}

/// The margin a bound is judged on - and among the regions containing a shape, the
/// most favourable of those.  A minimum on every side reads the smallest margin and a
/// maximum on every side the largest; `sides: any` turns each round, at least one side
/// making the bound: the largest for a minimum, the smallest for a maximum.
fn worse(largest: bool, a: (i128, i128), b: (i128, i128)) -> bool {
    if largest { larger(a, b) } else { larger(b, a) }
}

/// Tiled enclosure engine.  Each enclosed region is owned by the tile holding its
/// centroid and tested once against the enclosing regions in that tile (core +
/// halo) — suited to the small features (pins, vias) enclosure targets.
///
/// A maximum reads the same margins and turns the comparison round: the largest margin
/// of a shape, where a minimum reads the smallest.  Two things it leaves out on
/// purpose: a shape no enclosing region contains has no margin to be too large, so it
/// is skipped rather than reported - that absence is the minimum's concern - and the
/// coincidence flags and the wall reality check, which only ever shrink a measured
/// margin and for an upper bound err toward passing.
pub fn run(
    kind: Kind,
    rule: &RuleDefinition,
    layout: &FlatLayout,
    dbu_to_um: f64,
    merged: &SharedCache,
    sides: Sides,
) -> Vec<Violation> {
    let max = kind == Kind::Max;
    let opposite_value = rule.num("opposite_value");
    if rule.params.contains_key("opposite_value")
        && (max
            || sides != Sides::Opposite
            || !opposite_value.is_some_and(|v| v.is_finite() && v >= 0.0 && v <= rule.value))
    {
        eprintln!(
            "[{}] opposite_value requires min_enclosure with sides: opposite and a number \
             between zero and value",
            rule.id
        );
        return vec![];
    }
    let opposite_dbu = opposite_value.map(|v| Limit::at_least(v, dbu_to_um).dbu());
    // Which margin of a shape the bound is judged on: see `worse`.
    let largest = max != matches!(sides, Sides::Any | Sides::Opposite | Sides::Corner);
    let Some(euclidian) = euclidian(rule, kind.name()) else {
        return vec![];
    };
    let enclosing_layer = &rule.layers[0];
    let enclosed_layer = &rule.layers[1];
    let (al, ad) = (
        enclosing_layer.gds_layer as i16,
        enclosing_layer.gds_datatype as i16,
    );
    let (bl, bd) = (
        enclosed_layer.gds_layer as i16,
        enclosed_layer.gds_datatype as i16,
    );

    merged.ensure(layout, al, ad);
    merged.ensure(layout, bl, bd);
    let a_halo = merged.halo_of(al, ad) as i64;
    let b_halo = merged.halo_of(bl, bd) as i64;

    println!(
        "[{}] Checking {} {} {:.2} µm of {} within {}",
        rule.id,
        kind.name(),
        kind.op(),
        rule.value,
        enclosed_layer.name,
        enclosing_layer.name
    );
    let (title, cmp) = (kind.label(), kind.cmp());

    let tile = merged.tile_dbu() as i64;
    // The bound on the grid: a minimum rounds up, a maximum down, and every margin is
    // then an integer - or the root of a ratio of integers - under it or not.
    let limit = match kind {
        Kind::Min => Limit::at_least(rule.value, dbu_to_um),
        Kind::Max => Limit::at_most(rule.value, dbu_to_um),
    };
    let value = rule.value;
    let rid = rule.id.as_str();
    let aname = enclosing_layer.name.as_str();
    let bname = enclosed_layer.name.as_str();
    // KLayout's `enclosed` only checks enclosed shapes that actually overlap an enclosing
    // region (a via far from any MIM is not a MIM via).  Opt-in via the `interacting_only`
    // param so the default "must be inside" behaviour (e.g. Cont within Metal1) is unchanged.
    let interacting_only = rule.num("interacting_only").is_some_and(|v| v != 0.0);
    // Ignore inner edges coincident with the enclosing contour (clip artifacts of an
    // `intersection`-derived enclosed layer) — mirrors KLayout's `consider_intersecting_
    // edges: false` / `without_distance(0)` rule flags.  Off by default: a genuinely flush
    // edge is a real 0-margin violation (e.g. Rppd.b).
    let skip_coincident = !max && rule.num("skip_coincident").is_some_and(|v| v != 0.0);
    // Stronger, region-level variant: skip the *whole* enclosed region if any of its edges
    // is coincident with the enclosing contour — i.e. the region reaches the boundary and
    // is not "surrounded entirely by" the enclosing layer.  NW.e's title says exactly that:
    // a tie crossing the NWell edge is external-tie territory (NW.d), not NW.e's.  This is
    // also halo-robust: the clip is a local property of the region, unlike its remaining
    // margins whose tile ownership can shift with per-suite halos.
    let skip_clipped = !max && rule.num("skip_clipped").is_some_and(|v| v != 0.0);
    // `sides: adjacent` only: the margin below which a side starts asking something of
    // the sides bordering it.
    let trigger = dbu(rule, "trigger", dbu_to_um).unwrap_or(0) as f64;
    // `sides: line_end` only: what counts as a narrow track, and how far it must run
    // before it is a line rather than a notch.
    let max_width = dbu(rule, "max_width", dbu_to_um).unwrap_or(i64::MAX / 4);
    let min_length = dbu(rule, "min_length", dbu_to_um).unwrap_or(0);
    // A minimum reads only the pairs under the value; a maximum has to see them all to
    // find the largest.
    let cutoff = (!max).then_some(limit.dbu());
    let um = |x: f64| x * dbu_to_um;

    // `over`, a layer param: only a pair whose stretch lies over that layer counts -
    // KLayout's `.ext_and(Activ)` on a margin read.  TGO.c reads the gate to the
    // oxide's edge where that edge crosses the Activ; the oxide's edge past the
    // Activ's end is TGO.a's.
    let over_key = rule.num("over").map(|l| {
        let dt = rule.num("over_dt").unwrap_or(0.0);
        (l as i16, dt as i16)
    });
    if let Some((ol, od)) = over_key {
        merged.ensure(layout, ol, od);
    }
    let labeled = merged.kin(bl, bd, true);
    let map_a_arc = merged.tiles(al, ad);
    let map_a = &*map_a_arc;
    let map_b_arc = merged.tiles(bl, bd);
    let map_b = &*map_b_arc;
    let a_boxes = boxes_of(map_a, tile);
    let b_boxes = boxes_of(map_b, tile);
    let over_arc = over_key.map(|(ol, od)| merged.tiles(ol, od));
    let over = over_arc.as_ref().map(|m| (&**m, boxes_of(m, tile)));
    // Read just outside the inner wall, where the margin lies: a wall flush with the
    // layer's own edge has its margin off the layer, and is not the rule's (an
    // nSD:block ending with the Activ wants no SalBlock past it there).  A closest
    // approach read at a corner is read just past the corner, the way it was read; a
    // touch at a corner has no margin to lie anywhere, and the wall along the touching
    // boundary is read on its own.
    // `facing` reads the margins across one axis alone: an inner wall that is vertical
    // for x, horizontal for y, against the outer wall parallel to it.
    let Some(facing) = super::super::params::facing_axis(rule, kind.name()) else {
        return vec![];
    };
    let facing_pair = |p: &crate::geom::MarginPair| -> bool {
        let ((x0, y0), (x1, y1)) = p.wall;
        match facing {
            None => true,
            Some(_) if p.oblique => false,
            Some(Axis::X) => x0 == x1,
            Some(Axis::Y) => y0 == y1,
        }
    };
    let over_pair = |p: &crate::geom::MarginPair| -> bool {
        let Some((m, bx)) = &over else {
            return true;
        };
        let (px, py) = if p.oblique {
            if p.num == 0 {
                return false;
            }
            let (x1, y1, x2, y2) = p.edge;
            let (dx, dy) = (x2 - x1, y2 - y1);
            let len = (dx * dx + dy * dy).sqrt();
            (x1 + dx / len * 1.5, y1 + dy / len * 1.5)
        } else {
            let (a, b) = p.wall;
            let (dx, dy) = ((b.0 - a.0) as f64, (b.1 - a.1) as f64);
            let len = (dx * dx + dy * dy).sqrt();
            if len == 0.0 {
                return true;
            }
            let (mx, my) = ((a.0 + b.0) as f64 * 0.5, (a.1 + b.1) as f64 * 0.5);
            // Material lies on the left of every segment of an outline; the right is out.
            (mx + dy / len * 1.5, my - dx / len * 1.5)
        };
        point_in_layer_at_own_tile(m, bx, tile, (px, py))
    };
    // Whether an inner wall is the shape's own and not where a tile cut it: just past
    // the wall, on its empty side, the enclosed layer goes on if it is a cut.  Read in
    // the tile that holds the point, whose copy is exact there.  A cut wall lies in
    // the enclosing layer's material and faces its far wall at whatever distance the
    // tile line happened to fall, a margin that is no one's - a 45 µm shape under a
    // maximum read a margin at every tile line it crossed.
    let real_wall = |(p, q): Seg| {
        let (dx, dy) = ((q.0 - p.0) as f64, (q.1 - p.1) as f64);
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return false;
        }
        let (mx, my) = ((p.0 + q.0) as f64 * 0.5, (p.1 + q.1) as f64 * 0.5);
        // Material lies on the left of every segment of an outline; the right is out.
        let probe = (mx + dy / len * 1.5, my - dx / len * 1.5);
        !point_in_layer_at_own_tile(map_b, &b_boxes, tile, probe)
    };
    let empty: Vec<MergedPoly> = Vec::new();
    // The enclosed layer as stitched regions, so a shape spanning tiles - a seal
    // ring's contact ring, a MIM plate - is one shape with one worst margin whatever
    // the tile, and not a report per piece of it that moved with the tile size.
    // Every piece with a core part is scanned in its own tile and the reports of a
    // region are reduced to the worst afterwards.
    // The stitch names the pieces at the tile lines; a copy lying strictly inside its
    // core is a whole shape and a region of its own, numbered on from the stitch's.
    let mut keys: Vec<(i32, i32)> = map_b.keys().copied().collect();
    keys.sort_unstable();
    // Each tile numbers its whole shapes from its own base, past every earlier tile's
    // copies, so the tiles are done side by side and no two ids meet.
    let mut base = labeled.regions.len();
    let bases: Vec<usize> = keys
        .iter()
        .map(|k| {
            let b = base;
            base += map_b[k].len();
            b
        })
        .collect();
    let per_tile: Vec<TilePieces> = keys
        .par_iter()
        .zip(bases.par_iter())
        .map(|(&k, &b)| {
            let mut next = b;
            let pieces = labeled.pieces_of(k, &b_boxes[&k].0, tile as i32, &mut next);
            (k, pieces)
        })
        .collect();
    // A reading of the shape as a whole - a maximum, the endcap, the bordering sides,
    // and whether it is enclosed at all - needs every wall in one view: the region is
    // put together from its pieces and read once, in the tile that holds its marker.
    // A minimum reads wall by wall, and every piece in its own tile will do.
    let whole = max
        || matches!(
            sides,
            Sides::Any | Sides::Opposite | Sides::Adjacent | Sides::Corner
        );
    let jobs: Vec<Job> = if whole {
        // The stitched regions, put together and filed under the tile holding their
        // marker; the whole shapes of each tile stay with it, side by side.
        let mut pieces: Vec<Vec<&MergedPoly>> = vec![Vec::new(); labeled.regions.len()];
        for (k, ps) in &per_tile {
            for &(i, rid) in ps {
                if rid < labeled.regions.len() {
                    pieces[rid].push(&map_b[k][i]);
                }
            }
        }
        let assembled: Vec<((i32, i32), Shape)> = pieces
            .into_par_iter()
            .enumerate()
            .filter_map(|(rid, ps)| {
                let (mx, my) = labeled.regions[rid].marker;
                let owner = (
                    (mx / tile as f64).floor() as i32,
                    (my / tile as f64).floor() as i32,
                );
                let shape = if ps.len() == 1 {
                    Cow::Borrowed(ps[0])
                } else {
                    let owned: Vec<MergedPoly> = ps.into_iter().cloned().collect();
                    let unioned =
                        crate::merge::compose_tile(crate::merge::VirtualOp::Union, &[&owned]);
                    Cow::Owned(
                        unioned
                            .into_iter()
                            .find(|m| crate::merge::point_in_merged(mx, my, m))?,
                    )
                };
                Some((owner, (shape, rid)))
            })
            .collect();
        let mut stitched: HashMap<(i32, i32), Assembled> = HashMap::new();
        for (owner, shape) in assembled {
            stitched.entry(owner).or_default().push(shape);
        }
        let stitched = std::sync::Mutex::new(stitched);
        let mut jobs: Vec<Job> = per_tile
            .par_iter()
            .map(|(k, ps)| {
                let polys = &map_b[k];
                let mut v: Assembled = ps
                    .iter()
                    .filter(|(_, rid)| *rid >= labeled.regions.len())
                    .map(|&(i, rid)| (Cow::Borrowed(&polys[i]), rid))
                    .collect();
                if let Some(more) = stitched.lock().expect("stitched").remove(k) {
                    v.extend(more);
                }
                (*k, Shapes::Owned(v), true)
            })
            .collect();
        // A marker can fall in a tile the enclosed layer has no copy in - a ring's
        // hole - and its region is read there all the same.
        for (k, v) in stitched.into_inner().expect("stitched") {
            jobs.push((k, Shapes::Owned(v), true));
        }
        jobs
    } else {
        per_tile
            .iter()
            .map(|(k, ps)| (*k, Shapes::Indexed(ps), false))
            .collect()
    };
    let found: Vec<Report> = jobs
        .par_iter()
        .flat_map_iter(|&((tx, ty), ref b_polys, exact)| {
            let core = Core {
                x0: tx as i64 * tile,
                y0: ty as i64 * tile,
                x1: (tx as i64 + 1) * tile,
                y1: (ty as i64 + 1) * tile,
            };
            // A tile's copy of the enclosed layer is exact within its core and halo and
            // no further: a wall past that may be where the copy ran out, not where the
            // shape ends - a piece of active whose left part lay outside this tile's
            // reach showed a wall a coincident poly edge measured as no margin at all.
            // Every real wall lies in some tile's core, and is measured there.
            let zone = (
                core.x0 - b_halo,
                core.y0 - b_halo,
                core.x1 + b_halo,
                core.y1 + b_halo,
            );
            let in_zone = |(x1, y1, x2, y2): (f64, f64, f64, f64)| {
                if exact {
                    return true;
                }
                let (mx, my) = ((x1 + x2) * 0.5, (y1 + y2) * 0.5);
                mx >= zone.0 as f64 && mx <= zone.2 as f64 && my >= zone.1 as f64 && my <= zone.3 as f64
            };
            let real_wall = |seg: Seg| exact || real_wall(seg);
            // A touch read at the core's edge is the piece's cut, not the shape's
            // boundary: the wall carries on into the next tile, which reads it whole.
            let at_cut = |(x1, y1, _, _): (f64, f64, f64, f64)| {
                !exact
                    && (x1 == core.x0 as f64
                        || x1 == core.x1 as f64
                        || y1 == core.y0 as f64
                        || y1 == core.y1 as f64)
            };
            // A closest approach read at the core's edge from a wall the tile cut:
            // the wall goes on, and its true closest approach to the outer wall may
            // lie past the cut - read on the whole wall, and kept only where that
            // closest point is this core's, so every tile names the same one.  A gate
            // ending on a tile line read 0.0707 to a chamfer from its cut vertex.
            // `None`: the point is a vertex of the shape itself, not a cut - keep the
            // read; `Some(None)`: a cut whose whole wall's closest point is another
            // tile's; `Some(Some(..))`: the read on the whole wall.
            type Reread = Option<Option<((i128, i128), (f64, f64, f64, f64))>>;
            let uncut = |p: &crate::geom::MarginPair, whole: &MergedPoly, piece: &Outline| -> Reread {
                let (wx1, wy1) = (p.edge.0, p.edge.1);
                let on_wall = |w: Seg| {
                    let (d0, d1) = (
                        (w.0.0 as f64 - wx1, w.0.1 as f64 - wy1),
                        (w.1.0 as f64 - wx1, w.1.1 as f64 - wy1),
                    );
                    // The cut point lies on the whole wall, strictly between its ends.
                    let cross = d0.0 * d1.1 - d0.1 * d1.0;
                    let dot = d0.0 * d1.0 + d0.1 * d1.1;
                    cross.abs() < 0.5 * ((d0.0 * d0.0 + d0.1 * d0.1).sqrt() + 1.0) && dot < 0.0
                };
                let rings = whole.rings();
                for ring in rings {
                    let n = ring.len();
                    for i in 0..n {
                        let w: Seg = (
                            (ring[i].x as i64, ring[i].y as i64),
                            (ring[(i + 1) % n].x as i64, ring[(i + 1) % n].y as i64),
                        );
                        if !on_wall(w) {
                            continue;
                        }
                        let (num, den, on_a, on_b) = crate::geom::seg_closest(w, p.outer);
                        if !core.owns(on_a.0, on_a.1) {
                            return Some(None);
                        }
                        return Some(Some(((num, den), (on_a.0, on_a.1, on_b.0, on_b.1))));
                    }
                }
                // A vertex of the copy: the shape's own corner, or - on a layer whose
                // copies are clipped - a clip's.  A clip meets a wall the shape does
                // not have; where one of the walls at the vertex is no wall of the
                // shape, the read is the clip's and the tile past it reads the wall.
                let c = (wx1.round() as i64, wy1.round() as i64);
                let clipped = piece
                    .segs()
                    .iter()
                    .filter(|w| w.0 == c || w.1 == c)
                    .any(|&w| !real_wall(w));
                if clipped { Some(None) } else { None }
            };
            let a_tile: &Vec<MergedPoly> = map_a.get(&(tx, ty)).map(|t| &**t).unwrap_or(&empty);
            let a_conv: Vec<Outline> = a_tile.iter().map(Outline::new).collect();
            let mut grid_query = crate::merge::CellGridQuery::new(a_conv.len());
            // The line-end caps of each enclosing shape of the tile, found once: a
            // track's caps are the same for every via on it, and finding them walks
            // every pair of the track's walls.
            let a_caps: Vec<std::cell::OnceCell<Vec<Seg>>> =
                a_conv.iter().map(|_| std::cell::OnceCell::new()).collect();

            // What this tile found: the region, the wall and the margin the report is
            // about (none for a report without one), the tile, and the report.
            let mut out: Vec<Report> = Vec::new();
            let b_tile: &[MergedPoly] = map_b.get(&(tx, ty)).map(|t| t.as_slice()).unwrap_or(&[]);
            for (bm, region, index) in b_polys.iter(b_tile) {
                // Every real wall lies in some tile's core and is read there, so a
                // tile reads the part of the shape in its core and no more: a piece
                // cut to the core has the same walls there, its cut walls are dropped
                // as any tile cut's are, and the enclosing layer it needs is the layer
                // over the core - not over the whole of a shape that runs on for forty
                // tiles, which every tile it ran through was assembling for its own
                // sliver.  Cut at the core and not the zone, so the two tiles' pieces
                // of one wall meet at a vertex and are one wall again in the reduction.
                let (bx0, by0, bx1, by1) = match index {
                    Some(i) => b_boxes[&(tx, ty)].0[i],
                    None => crate::merge::poly_bbox(bm),
                };
                let in_core_whole = bx0 as i64 >= core.x0
                    && by0 as i64 >= core.y0
                    && bx1 as i64 <= core.x1
                    && by1 as i64 <= core.y1;
                // A copy lying within its core has no cut wall: a cut lies on the
                // zone's edge.  Nearly every contact is one, and its walls are read
                // without a probe apiece.
                let cuttable = !exact && !in_core_whole;
                let parts: Vec<Cow<MergedPoly>> = if exact || in_core_whole {
                    vec![Cow::Borrowed(bm)]
                } else {
                    crate::merge::clip_to_box(vec![bm.clone()], core.x0, core.y0, core.x1, core.y1)
                        .into_iter()
                        .map(|piece| Cow::Owned(split_at_core(piece, bm, &core)))
                        .collect()
                };
            // Where a report on the shape as a whole is placed: the region's marker,
            // the same from whichever tile's piece it comes, or the centroid of a shape
            // whole within its core.
            let (cxd, cyd) = match labeled.regions.get(region) {
                Some(r) => r.marker,
                None => merged_centroid_dbu(bm),
            };
            for bm in &parts {
                let bm: &MergedPoly = bm;
                if bm.outer.len() < 3 {
                    continue;
                }
                let bp = Outline::new(bm);
                let assembled: Vec<MergedPoly>;
                let assembled_o: Vec<Outline>;
                let mut cached_caps = true;
                let a_here: &[Outline] = match outer_over(
                    map_a,
                    tile,
                    a_halo,
                    &core,
                    bm,
                    limit.dbu(),
                    !exact,
                ) {
                    Some(polys) => {
                        assembled = polys;
                        assembled_o = assembled.iter().map(Outline::new).collect();
                        cached_caps = false;
                        &assembled_o
                    }
                    None => &a_conv,
                };
                // The enclosing shapes near the piece, by the tile's grid of their
                // boxes: a contact was boxed against every shape of metal in the tile,
                // a hundred and more, and eight million contacts made that the rule.
                let near: Vec<usize> = if cached_caps {
                    match a_boxes.get(&(tx, ty)) {
                        Some((_, grid)) => {
                            let (x0, y0, x1, y1) = bp.bbox;
                            let mut near: Vec<usize> = grid
                                .covering(
                                    (x0 as i32, y0 as i32, x1 as i32, y1 as i32),
                                    &mut grid_query,
                                )
                                .iter()
                                .map(|&i| i as usize)
                                .collect();
                            // Preserve polygon order when equal margins choose a marker.
                            near.sort_unstable();
                            near
                        }
                        None => Vec::new(),
                    }
                } else {
                    (0..a_here.len()).collect()
                };
                // The stretch of the inner wall a pair was read on, in µm.
                let edge_um =
                    |(x1, y1, x2, y2): (f64, f64, f64, f64)| (um(x1), um(y1), um(x2), um(y2));

                // Per wall of the enclosed shape, its margin in the best case among the
                // enclosing shapes containing it - a wall is clear if any of them clears
                // it - each read as the worst of that shape's pairs on the wall.  A
                // maximum reads the shape as a whole: its largest margin.
                let mut walls: Walls = Walls::new();
                let mut best: Option<Read> = None;
                let mut any_contained = false;
                let mut clipped = false;
                // The shapes holding the piece whole, for `adjacent`, which reads its
                // sides on its own and needs no pair from here - unless a clip is to
                // be told from a margin of nothing, which only the pairs see.
                let mut contained: Vec<usize> = Vec::new();
                for &i in &near {
                    let a = &a_here[i];
                    if !all_inside(&bp, a) {
                        continue;
                    }
                    any_contained = true;
                    if sides == Sides::Adjacent {
                        contained.push(i);
                        if !skip_clipped {
                            continue;
                        }
                    }
                    let first = bp.segs()[0];
                    let first_edge = (
                        first.0.0 as f64,
                        first.0.1 as f64,
                        first.1.0 as f64,
                        first.1.1 as f64,
                    );
                    if sides == Sides::Corner {
                        let (m, (x, y)) = corner_margin(&bp, a);
                        let m = m as i128;
                        let worst = ((m * m, 1), (x as f64, y as f64, x as f64, y as f64));
                        if best.is_none_or(|(b, _)| worse(largest, b, worst.0)) {
                            best = Some(worst);
                        }
                        continue;
                    }
                    if (sides == Sides::Any && !max) || sides == Sides::Opposite {
                        let m = if let Some(other) = opposite_dbu {
                            asymmetric_opposite_margin(&bp, a, other)
                        } else if sides == Sides::Opposite {
                            opposite_margin(&bp, a, max)
                        } else {
                            endcap_margin(&bp, a)
                        } as i128;
                        let worst = ((m * m, 1), first_edge);
                        if best.is_none_or(|(b, _)| worse(largest, b, worst.0)) {
                            best = Some(worst);
                        }
                        continue;
                    }
                    let (pairs, coincident) =
                        margin_pairs(&bp, a, cutoff, skip_coincident, euclidian);
                    clipped |= coincident;
                    // Wall reality check: a pair measured against outer geometry beyond
                    // this bucket's reliable zone can see a fake wall where the union was
                    // truncated; probing just past the wall in the probe's own tile
                    // (complete there) exposes and drops it.
                    let mut here: Walls = Walls::new();
                    let mut worst: Option<Read> = None;
                    for mut p in pairs {
                        if cuttable
                            && (!in_zone(p.edge) || !real_wall(p.wall) || (p.oblique && p.num == 0 && at_cut(p.edge)))
                        {
                            continue;
                        }
                        if cuttable && p.oblique && at_cut(p.edge) {
                            match uncut(&p, bm, &bp) {
                                Some(Some(((num, den), edge))) => {
                                    p.num = num;
                                    p.den = den;
                                    p.edge = edge;
                                }
                                Some(None) => continue,
                                None => {}
                            }
                        }
                        if !over_pair(&p) {
                            continue;
                        }
                        if !facing_pair(&p) {
                            continue;
                        }
                        if !max && point_in_layer_at_own_tile(map_a, &a_boxes, tile, p.probe) {
                            continue;
                        }
                        let m = ((p.num, p.den), p.edge);
                        if worst.is_none_or(|(w, _)| worse(largest, m.0, w)) {
                            worst = Some(m);
                        }
                        let e = here.entry(Walls::key(&p), m);
                        if worse(largest, m.0, e.0) || (same(m.0, e.0) && longer(m.1, e.1)) {
                            *e = m;
                        }
                    }
                    if max {
                        // A maximum with no facing wall at all has nothing to read.
                        if let Some(m) = worst
                            && best.is_none_or(|(b, _)| worse(largest, b, m.0))
                        {
                            best = Some(m);
                        }
                        continue;
                    }
                    // The best case per wall: the first containing shape sets it, a
                    // later one raises a wall it clears or reads with more room.
                    if walls.is_empty() && best.is_none() {
                        walls = here;
                        best = Some(((i128::MAX / 4, 1), first_edge));
                    } else {
                        for (w, m) in walls.0.iter_mut() {
                            match here.get(w) {
                                Some(h) if worse(largest, m.0, h.0) => *m = *h,
                                Some(_) => {}
                                None => *m = ((i128::MAX / 4, 1), m.1),
                            }
                        }
                    }
                }
                if skip_clipped && clipped {
                    continue; // reaches the enclosing boundary: not "surrounded entirely"
                }

                // `line_end` measures only where the enclosing shape's track ends: find
                // the caps, then the via side facing one.
                if sides == Sides::LineEnd {
                    let caps: Vec<Seg> = near
                        .iter()
                        .map(|&i| (i, &a_here[i]))
                        .filter(|(_, a)| all_inside(&bp, a) || regions_interact(&bp, a))
                        .flat_map(|(i, a)| {
                            if cached_caps {
                                a_caps[i]
                                    .get_or_init(|| line_end_segs(a, max_width, min_length))
                                    .clone()
                            } else {
                                line_end_segs(a, max_width, min_length)
                            }
                        })
                        .collect();
                    for &seg in bp.segs() {
                        let ((sx1, sy1), (sx2, sy2)) = seg;
                        if cuttable
                            && (!in_zone((sx1 as f64, sy1 as f64, sx2 as f64, sy2 as f64))
                                || !real_wall(seg))
                        {
                            continue;
                        }
                        let Some((num, den)) = margin_to_caps(seg, &caps) else {
                            continue;
                        };
                        if !limit.broken_by_sq(num, den) {
                            continue;
                        }
                        let margin = um((num as f64 / den as f64).sqrt());
                        let ((ax, ay), (bx, by)) = seg;
                        let (ax, ay, bx, by) =
                            (um(ax as f64), um(ay as f64), um(bx as f64), um(by as f64));
                        out.push((
                            region,
                            Some(seg),
                            Some((num, den)),
                            (tx, ty),
                            Violation::edge(
                                rid,
                                title,
                                format!(
                                    "{bname} at a {aname} line end: enclosed {margin:.4} µm \
                                     {cmp} {value:.2} µm at ({ax:.4}, {ay:.4})-({bx:.4}, {by:.4}) µm"
                                ),
                                ax,
                                ay,
                                bx,
                                by,
                            ),
                        ));
                    }
                    continue;
                }

                // `adjacent` is decided per side rather than by a reduction: a side under
                // `trigger` is allowed to be short only if the sides bordering it are not.
                if sides == Sides::Adjacent {
                    let containing: Vec<&Outline> = near
                        .iter()
                        .filter(|i| contained.contains(i) || regions_interact(&bp, &a_here[**i]))
                        .map(|&i| &a_here[i])
                        .collect();
                    if containing.is_empty() {
                        continue;
                    }
                    let m = side_margins(&bp, &containing);
                    let value_dbu = limit.dbu() as f64;
                    for i in 0..m.len() {
                        if m[i] >= trigger {
                            continue; // this side is not short: it asks nothing of its neighbours
                        }
                        let Some(&worst) = bordering(&bp, i)
                            .iter()
                            .map(|&j| &m[j])
                            .min_by(|a, b| a.total_cmp(b))
                        else {
                            continue;
                        };
                        if worst >= value_dbu {
                            continue;
                        }
                        let ((x1, y1), (x2, y2)) = bp.segs()[i];
                        let (x1, y1, x2, y2) =
                            (um(x1 as f64), um(y1 as f64), um(x2 as f64), um(y2 as f64));
                        out.push((
                            region,
                            None,
                            None,
                            (tx, ty),
                            Violation::edge(
                                rid,
                                title,
                                format!(
                                    "{bname} within {aname}: side enclosed {:.4} µm < {:.2} µm \
                                     and a bordering side only {:.4} µm < {value:.2} µm at \
                                     ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm",
                                    um(m[i]),
                                    um(trigger),
                                    um(worst)
                                ),
                                x1,
                                y1,
                                x2,
                                y2,
                            ),
                        ));
                        break; // one report per shape, not one per short side
                    }
                    continue;
                }

                if !any_contained {
                    if max && !interacting_only {
                        continue; // nothing contains it: no margin to be too large
                    }
                    if interacting_only {
                        // Skip shapes that overlap no enclosing region at all — they
                        // are not subject to this enclosure rule.
                        let touching: Vec<(&MergedPoly, &Outline)> = near
                            .iter()
                            .map(|&i| &a_here[i])
                            .filter(|a| regions_interact(&bp, a))
                            .map(|a| (a.poly(), a))
                            .collect();
                        if touching.is_empty() {
                            continue;
                        }
                        // A shape crossing the enclosing boundary is *not* "surrounded
                        // entirely": under skip_clipped it is out of scope, same as a
                        // clip-coincident one.
                        if skip_clipped {
                            continue;
                        }
                        // Partial overlap: KLayout's `enclosed` still measures facing
                        // pairs whose inner edge lies inside the enclosing region and
                        // ignores pairs from the protruding part (verified empirically
                        // on pSD.c1: an abutted tie crossing the pSD edge is clean,
                        // while its inside lateral margins are still checked).  This is
                        // what an extension rule is - a cover reaching past the target
                        // it crosses by so much - and a maximum reads it the same way.
                        // Per wall for a minimum, the shape as a whole for a maximum.
                        let mut walls: Walls = Walls::new();
                        let mut worst: Option<Read> = None;
                        // Read by projection whatever the rule's metric: a shape
                        // crossing the enclosing boundary is an extension, and a
                        // closest approach read on the tile's piece of it took the
                        // cut vertices for corners (2560 Act.c on a 4 mm² design, all
                        // on tile lines).
                        for (am, a) in touching {
                            let (pairs, _) =
                                margin_pairs(&bp, a, cutoff, skip_coincident, euclidian);
                            for mut p in pairs {
                                if cuttable
                            && (!in_zone(p.edge) || !real_wall(p.wall) || (p.oblique && p.num == 0 && at_cut(p.edge)))
                        {
                                    continue;
                                }
                                if cuttable && p.oblique && at_cut(p.edge) {
                                    match uncut(&p, bm, &bp) {
                                        Some(Some(((num, den), edge))) => {
                                            p.num = num;
                                            p.den = den;
                                            p.edge = edge;
                                        }
                                        Some(None) => continue,
                                        None => {}
                                    }
                                }
                                if !over_pair(&p) || !facing_pair(&p) {
                                    continue;
                                }
                                // A touch at an angle is a corner of the crossing
                                // boundary itself, not a margin of the part inside.
                                if p.oblique && p.num == 0 {
                                    continue;
                                }
                                let (x1, y1, x2, y2) = p.edge;
                                let mid = ((x1 + x2) * 0.5, (y1 + y2) * 0.5);
                                if !inside_or_on(am, a, mid) {
                                    continue; // pair on the protruding part
                                }
                                if !max
                                    && point_in_layer_at_own_tile(map_a, &a_boxes, tile, p.probe)
                                {
                                    continue;
                                }
                                let m = ((p.num, p.den), p.edge);
                                if worst.is_none_or(|(w, _)| worse(largest, m.0, w)) {
                                    worst = Some(m);
                                }
                                let e = walls.entry(Walls::key(&p), m);
                                if worse(largest, m.0, e.0) {
                                    *e = m;
                                } else if same(m.0, e.0) {
                                    // Equal projected margins on separate parts
                                    // of one wall contribute their full extent,
                                    // just as the cross-tile reduction does.
                                    // Keep the usual closest-approach selection
                                    // for oblique/corner reads.
                                    if !p.oblique && let Some(joined) = joined_stretch(e.1, m.1) {
                                        e.1 = joined;
                                    } else if longer(m.1, e.1) {
                                        *e = m;
                                    }
                                }
                            }
                        }
                        let reports: Vec<(Option<Seg>, Read)> = if max {
                            worst.into_iter().map(|m| (None, m)).collect()
                        } else {
                            walls.0.into_iter().map(|(w, m)| (Some(w), m)).collect()
                        };
                        for (wall, ((num, den), e)) in reports {
                            if !limit.broken_by_sq(num, den) {
                                continue;
                            }
                            let d = um((num as f64 / den as f64).sqrt());
                            let (x1, y1, x2, y2) = edge_um(e);
                            out.push((
                                region,
                                wall,
                                Some((num, den)),
                                (tx, ty),
                                Violation::edge(
                                    rid,
                                    title,
                                    format!(
                                        "enclosure {d:.4} µm {cmp} {value:.2} µm of {bname} within \
                                         {aname} at ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm"
                                    ),
                                    x1,
                                    y1,
                                    x2,
                                    y2,
                                ),
                            ));
                        }
                        continue;
                    }
                    let (cx, cy) = (um(cxd), um(cyd));
                    out.push((
                        region,
                        None,
                        None,
                        (tx, ty),
                        Violation::point(
                            rid,
                            title,
                            format!(
                                "shape on {bname} not enclosed by {aname} at ({cx:.4}, {cy:.4}) µm"
                            ),
                            cx,
                            cy,
                        ),
                    ));
                } else if max || matches!(sides, Sides::Any | Sides::Opposite | Sides::Corner) {
                    if let Some(((num, den), e)) = best
                        && num < i128::MAX / 4
                        && limit.broken_by_sq(num, den)
                    {
                        let d = um((num as f64 / den as f64).sqrt());
                        let (x1, y1, x2, y2) = edge_um(e);
                        let message = if let Some(other) = opposite_value {
                            format!(
                                "no opposite pair encloses {bname} within {aname} by \
                                 {value:.4} µm on one side and {other:.4} µm on the other \
                                 at ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm"
                            )
                        } else {
                            format!(
                                "enclosure {d:.4} µm {cmp} {value:.2} µm of {bname} within \
                                 {aname} at ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm"
                            )
                        };
                        out.push((
                            region,
                            None,
                            Some((num, den)),
                            (tx, ty),
                            Violation::edge(
                                rid,
                                title,
                                message,
                                x1,
                                y1,
                                x2,
                                y2,
                            ),
                        ));
                    }
                } else {
                    for (wall, ((num, den), e)) in walls.0 {
                        if num >= i128::MAX / 4 || !limit.broken_by_sq(num, den) {
                            continue;
                        }
                        let d = um((num as f64 / den as f64).sqrt());
                        let (x1, y1, x2, y2) = edge_um(e);
                        out.push((
                            region,
                            Some(wall),
                            Some((num, den)),
                            (tx, ty),
                            Violation::edge(
                                rid,
                                title,
                                format!(
                                    "enclosure {d:.4} µm {cmp} {value:.2} µm of {bname} within \
                                     {aname} at ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm"
                                ),
                                x1,
                                y1,
                                x2,
                                y2,
                            ),
                        ));
                    }
                }
            }
            }
            out.into_iter()
        })
        .collect();

    // One report per run of violating walls of a region: walls that share a vertex
    // are one run, which joins the two sides of a corner into one report and the two
    // pieces of a wall cut at a tile line back into one wall, so a shape short on one
    // side is one report whatever the tile, and a comb short at three fingers is
    // three.  Each run reports its worst wall.  A report without a wall - a shape not
    // enclosed at all, a maximum, an endcap, a bordering-side reading - is one per
    // region, the worst or else the first in tile order, so the pick does not depend
    // on the order the tiles were scanned in.
    let mut by_region: HashMap<usize, Vec<Report>> = HashMap::new();
    for r in found {
        by_region.entry(r.0).or_default().push(r);
    }
    let mut regions: Vec<usize> = by_region.keys().copied().collect();
    regions.sort_unstable();
    // A wall is read as its pieces, one per tile, and a piece's ends are where the
    // tile cut it: the runs join by the walls of the region put together, so the
    // corner where a wall meets the next is the same point in every piece's reading
    // of it - a ring's bottom wall, cut 0.095 short of its corner by a tile line, met
    // its right wall in the piece the line left clean, and the two were two runs at
    // one tile size and one at another.  A wall not on any of the whole region's -
    // a corner read as a wall of no length - keeps its own.
    let whole_walls: HashMap<usize, Vec<Seg>> = {
        let mut pieces: HashMap<usize, Vec<&MergedPoly>> = HashMap::new();
        for (k, ps) in &per_tile {
            for &(i, rid) in ps {
                if by_region
                    .get(&rid)
                    .is_some_and(|rs| rs.iter().any(|r| r.1.is_some()))
                {
                    pieces.entry(rid).or_default().push(&map_b[k][i]);
                }
            }
        }
        pieces
            .into_par_iter()
            .map(|(rid, ps)| {
                let owned: Vec<MergedPoly> = ps.into_iter().cloned().collect();
                let unioned = crate::merge::union_pieces(owned);
                let mut segs = Vec::new();
                for m in &unioned {
                    for ring in m.rings() {
                        let n = ring.len();
                        for i in 0..n {
                            let (a, b) = (ring[i], ring[(i + 1) % n]);
                            segs.push(((a.x as i64, a.y as i64), (b.x as i64, b.y as i64)));
                        }
                    }
                }
                (rid, segs)
            })
            .collect()
    };
    let on_whole = |region: usize, w: Seg| -> Seg {
        let Some(segs) = whole_walls.get(&region) else {
            return w;
        };
        if w.0 == w.1 {
            return w;
        }
        segs.iter()
            .copied()
            .find(|&s| collinear(s, w) && within_seg(s, w.0) && within_seg(s, w.1))
            .unwrap_or(w)
    };
    let mut out = Vec::new();
    for region in regions {
        let reports = by_region.remove(&region).expect("keyed");
        let (walled, whole): (Vec<Report>, Vec<Report>) =
            reports.into_iter().partition(|r| r.1.is_some());
        // A shape not enclosed at all is reported as that and nothing else, as it was
        // when it was read whole: the piece of it inside the enclosing shape has its
        // walls' margins, and the piece outside says they are not the point.
        let unenclosed = whole.iter().any(|r| r.2.is_none());
        let mut walled = if unenclosed { Vec::new() } else { walled };
        // A corner on the outer contour is read as a margin of nothing on both walls
        // meeting there; where one of them lies along the contour, that wall is the
        // violation and the point on the other is not one of its own.  Dropped, so
        // it does not tie the walls either side of it into one run - which it did in
        // the tiles where the wall it sat on was whole and not in the ones where it
        // was cut.
        let along: Vec<(i64, i64)> = walled
            .iter()
            .filter(|r| edge_len2(&r.4) > 0.0 && r.2.is_some_and(|m| m.0 == 0))
            .flat_map(|r| {
                let (p, q) = r.1.expect("walled");
                [p, q]
            })
            .collect();
        walled.retain(|r| {
            if edge_len2(&r.4) > 0.0 {
                return true;
            }
            let (p, q) = r.1.expect("walled");
            !(along.contains(&p) || along.contains(&q))
        });
        if let Some(pick) = whole.into_iter().reduce(|a, b| {
            let better = match (b.2, a.2) {
                (Some(x), Some(y)) => worse(largest, x, y),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => b.3 < a.3,
            };
            if better { b } else { a }
        }) {
            out.push(pick.4);
        }
        if walled.is_empty() {
            continue;
        }
        let mut uf = crate::merge::UnionFind::new(walled.len());
        let mut at: HashMap<(i64, i64), usize> = HashMap::new();
        for (i, r) in walled.iter().enumerate() {
            let (p, q) = on_whole(region, r.1.expect("walled"));
            // A margin read along the wall is the wall's, and joins the runs at both
            // its ends; a closest approach read at an angle is the corner's alone - it
            // joins the run at that corner and does not carry the wall it was read on
            // into it.  An octagon in an octagon 9.995 across each diagonal is four
            // runs, whether or not a tile line cuts its straight walls in two.
            let vs: Vec<(i64, i64)> = match r.4.geometry {
                crate::violation::ViolationGeometry::Edge { x1, y1, x2, y2 } => {
                    let (dx, dy) = (x2 - x1, y2 - y1);
                    let (wx, wy) = ((q.0 - p.0) as f64, (q.1 - p.1) as f64);
                    let cross = dx * wy - dy * wx;
                    let along = (dx * dx + dy * dy).sqrt() * (wx * wx + wy * wy).sqrt();
                    if along > 0.0 && cross.abs() > 1e-6 * along {
                        vec![(
                            (x1 / dbu_to_um).round() as i64,
                            (y1 / dbu_to_um).round() as i64,
                        )]
                    } else {
                        vec![p, q]
                    }
                }
                _ => vec![p, q],
            };
            for v in vs {
                match at.get(&v) {
                    Some(&j) => uf.union(i, j),
                    None => {
                        at.insert(v, i);
                    }
                }
            }
        }
        let mut pick: HashMap<usize, usize> = HashMap::new();
        for i in 0..walled.len() {
            let root = uf.find(i);
            match pick.get(&root) {
                Some(&j) => {
                    let (mi, mj) = (walled[i].2.expect("margin"), walled[j].2.expect("margin"));
                    // At one margin the longer stretch, then the earlier tile: a
                    // corner touching the outer contour is the wall along it, not
                    // the wall ending there.
                    let (li, lj) = (edge_len2(&walled[i].4), edge_len2(&walled[j].4));
                    if worse(largest, mi, mj)
                        || (same(mi, mj) && (li > lj || (li == lj && walled[i].3 < walled[j].3)))
                    {
                        pick.insert(root, i);
                    }
                }
                None => {
                    pick.insert(root, i);
                }
            }
        }
        let mut chosen: Vec<(usize, usize)> = pick.into_iter().map(|(r, i)| (i, r)).collect();
        chosen.sort_unstable();
        // A wall the tiles cut is read as its pieces, one per tile; the run has them
        // all, and the report is the wall: the pick's stretch extended over the
        // stretches of the run's other walls on its line at its margin.
        let roots: Vec<usize> = (0..walled.len()).map(|i| uf.find(i)).collect();
        let mut walled: Vec<Option<Report>> = walled.into_iter().map(Some).collect();
        for (i, root) in chosen {
            let m = walled[i].as_ref().expect("once").2.expect("margin");
            let wall = walled[i].as_ref().expect("once").1.expect("walled");
            let mut v = walled[i].take().expect("once").4;
            let mates: Vec<&Report> = walled
                .iter()
                .enumerate()
                .filter(|(j, r)| roots[*j] == root && r.is_some())
                .map(|(_, r)| r.as_ref().expect("some"))
                .filter(|r| same(r.2.expect("margin"), m) && collinear(r.1.expect("walled"), wall))
                .collect();
            if !mates.is_empty() {
                extend_over(&mut v, &mates);
            }
            out.push(v);
        }
    }
    out
}

/// A piece cut to its core with the shape's own vertices on the core's edge put back
/// in its walls there.  The cut merges a stretch where the shape ends on the core line
/// with one where it runs on past it into one wall, and a wall is told real from cut by
/// one probe: the gf180 tap's COMP stepping out 0.01 at a contact, its step on a tile
/// line, read the cut beside the step as a margin of 0.01 (issue #64).
fn split_at_core(mut piece: MergedPoly, whole: &MergedPoly, core: &Core) -> MergedPoly {
    let on_line: Vec<IntPoint> = whole
        .rings()
        .flatten()
        .filter(|p| {
            let (x, y) = (p.x as i64, p.y as i64);
            x == core.x0 || x == core.x1 || y == core.y0 || y == core.y1
        })
        .copied()
        .collect();
    if on_line.is_empty() {
        return piece;
    }
    let split = |ring: &[IntPoint]| -> Option<Vec<IntPoint>> {
        let n = ring.len();
        let mut out = Vec::with_capacity(n);
        let mut grew = false;
        for i in 0..n {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            out.push(a);
            let horizontal = a.y == b.y && (a.y as i64 == core.y0 || a.y as i64 == core.y1);
            let vertical = a.x == b.x && (a.x as i64 == core.x0 || a.x as i64 == core.x1);
            if !horizontal && !vertical {
                continue;
            }
            // Along the wall from `a`: the shape's vertices strictly between its ends.
            let t = |p: &IntPoint| {
                if horizontal {
                    (p.x - a.x) * (b.x - a.x).signum()
                } else {
                    (p.y - a.y) * (b.y - a.y).signum()
                }
            };
            let len = if horizontal {
                (b.x - a.x).abs()
            } else {
                (b.y - a.y).abs()
            };
            let mut mids: Vec<IntPoint> = on_line
                .iter()
                .filter(|p| if horizontal { p.y == a.y } else { p.x == a.x })
                .filter(|p| (1..len).contains(&t(p)))
                .copied()
                .collect();
            mids.sort_unstable_by_key(t);
            mids.dedup();
            grew |= !mids.is_empty();
            out.extend(mids);
        }
        grew.then_some(out)
    };
    if let Some(r) = split(&piece.outer) {
        piece.outer = crate::merge::ring(r);
    }
    // Through `DerefMut` an empty `Holes` would grow a box for nothing.
    if !piece.holes.is_empty() {
        for h in piece.holes.iter_mut() {
            if let Some(r) = split(h) {
                *h = r;
            }
        }
    }
    piece
}

/// Whether two walls lie on one line.
/// Whether `p`, on the line of `s`, lies within `s`.
fn within_seg((a, b): Seg, p: (i64, i64)) -> bool {
    p.0 >= a.0.min(b.0) && p.0 <= a.0.max(b.0) && p.1 >= a.1.min(b.1) && p.1 <= a.1.max(b.1)
}

fn collinear((a0, a1): Seg, (b0, b1): Seg) -> bool {
    let cross = |p: (i64, i64), q: (i64, i64), r: (i64, i64)| {
        (q.0 - p.0) as i128 * (r.1 - p.1) as i128 - (q.1 - p.1) as i128 * (r.0 - p.0) as i128
    };
    cross(a0, a1, b0) == 0 && cross(a0, a1, b1) == 0
}

/// The report's stretch extended to the ends of the mates' stretches on its line, in
/// the geometry and in the message, which names the stretch the same way.
fn extend_over(v: &mut Violation, mates: &[&Report]) {
    let crate::violation::ViolationGeometry::Edge { x1, y1, x2, y2 } = v.geometry else {
        return;
    };
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return;
    }
    let along = |x: f64, y: f64| ((x - x1) * dx + (y - y1) * dy) / len2;
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    for r in mates {
        if let crate::violation::ViolationGeometry::Edge {
            x1: a,
            y1: b,
            x2: c,
            y2: d,
        } = r.4.geometry
        {
            for (x, y) in [(a, b), (c, d)] {
                let t = along(x, y);
                lo = lo.min(t);
                hi = hi.max(t);
            }
        }
    }
    if lo == 0.0 && hi == 1.0 {
        return;
    }
    let (nx1, ny1) = (x1 + dx * lo, y1 + dy * lo);
    let (nx2, ny2) = (x1 + dx * hi, y1 + dy * hi);
    let was = format!("({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4})");
    let now = format!("({nx1:.4}, {ny1:.4})-({nx2:.4}, {ny2:.4})");
    v.message = v.message.replace(&was, &now);
    v.geometry = crate::violation::ViolationGeometry::Edge {
        x1: nx1,
        y1: ny1,
        x2: nx2,
        y2: ny2,
    };
}
