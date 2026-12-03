// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared helpers used by several checks: the tile drivers and pairing engines that more
//! than one rule reads - spacing, enclosure, extension, angle and extent - and the
//! marker plumbing they share.  A family with a home of its own lives there instead; the
//! width scan is under [`super::width`].

use crate::geom::*;
use crate::layout::FlatLayout;
use crate::merge::{Core, MergedPoly, SharedCache, TileMap, poly_bbox, representative_point};
use crate::pdk::RuleDefinition;
use crate::violation::Violation;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

// ===========================================================================
// Region-to-region spacing engine.
//
// Spacing is measured between **merged** regions on the cached tiles; a pair within
// `value` is reported only if a caller-supplied `gate(a, b)` holds.  A plain
// `min_space` passes `|_, _| true`; its gates (`angle`, `net`, `width`, `length` - see
// [`super::space`]) supply a predicate.  Each violation is kept only if its gap
// midpoint lies in the tile core, so a pair seen from several overlapping tiles is
// reported once.
// ===========================================================================

/// Which pairs a spacing rule is about, in which direction, and in which metric.
#[derive(Clone, Copy)]
pub struct SpaceMode {
    /// Measure local convex corner pairs, leaving projected side gaps to their rules.
    corners: bool,
    /// Scan pairs that share area for their narrowest empty gap, rather than pairs that
    /// share none for their closest approach.  See [`facing_pairs_i`].
    overlapping: bool,
    /// Scan both kinds, each the way it is measured: a rule whose shapes may or may not
    /// overlap - GF180's PL.5b asks the space from a field poly to *its own* active,
    /// which the gate crosses, and to any other.
    both: bool,
    /// Measure L-infinity rather than euclidian.  See [`seg_seg_closest_square`].
    square: bool,
    /// Measure how deeply the pair penetrates rather than how far apart it is - the
    /// same facing-edge scan run inward.  Implies `overlapping`.
    inward: bool,
    /// Report two shapes of the two layers drawn edge to edge as a space of nothing.
    /// Off, an abutment along a run is no gap; a contact at an isolated point always is.
    abutting: bool,
    /// Two shapes that touch anywhere - along an edge or at a point - are related and
    /// no pair at all, wherever else they face each other (`abutting: related`): IHP's
    /// "unrelated" is "two regions which do not touch each other".
    related: bool,
}

/// A region's float outline, built the first time a reading asks for it: the spacing,
/// the gates and the facing scan are measured exactly on the integer boundary, and only
/// the square metric reads the µm contour.
struct LazyPoly<'a> {
    m: &'a MergedPoly,
    dbu_to_um: f64,
    cell: std::cell::OnceCell<Option<Poly>>,
}

impl LazyPoly<'_> {
    /// The µm outline, `None` for a degenerate region.
    fn poly(&self) -> Option<&Poly> {
        self.cell
            .get_or_init(|| poly_from_merged(self.m, self.dbu_to_um))
            .as_ref()
    }
}

/// The pairs of boxes `(x0, y0, x1, y1)` within `limit` of each other on both axes, as
/// `Outline::possibly_within` reads it: `(i, j)` with `i < j` within `a` alone, or
/// `a[i]` against `b[j]`, in the order the nested loop over them gives.  A sweep along
/// x: a tile of standard cells holds tens of thousands of cuts, and every cut against
/// every other was nearly all of a via spacing rule - ASAP7's V0.S.1 compared 1.5e10
/// pairs on an AES block, 4.8 s of its 5.9.
fn pairs_within(
    a: &[(i64, i64, i64, i64)],
    b: Option<&[(i64, i64, i64, i64)]>,
    limit: i64,
) -> Vec<(usize, usize)> {
    // Each box with its side (`a` first) and index, by its low x.
    let mut order: Vec<(i64, bool, usize)> =
        a.iter().enumerate().map(|(i, r)| (r.0, false, i)).collect();
    if let Some(b) = b {
        order.extend(b.iter().enumerate().map(|(j, r)| (r.0, true, j)));
    }
    order.sort_unstable();
    let rect = |(in_b, k): (bool, usize)| {
        if in_b {
            b.expect("a box of b")[k]
        } else {
            a[k]
        }
    };
    let mut out = Vec::new();
    for (n, &(_, pb, pi)) in order.iter().enumerate() {
        let p = rect((pb, pi));
        for &(qx0, qb, qi) in &order[n + 1..] {
            // Every later box starts at least this far right, and is out of reach too.
            if qx0 - p.2 >= limit {
                break;
            }
            if b.is_some() && pb == qb {
                continue;
            }
            let q = rect((qb, qi));
            if !boxes_within(p, q, limit) {
                continue;
            }
            out.push(match (b.is_some(), pb) {
                (true, false) => (pi, qi),
                (true, true) => (qi, pi),
                (false, _) => (pi.min(qi), pi.max(qi)),
            });
        }
    }
    // The nested loop's order: what a pair reports does not depend on it, but which of
    // two equal reports is kept does.
    out.sort_unstable();
    out
}

#[allow(clippy::too_many_arguments)]
fn check_tile<'a, G: Fn(&Outline, &Outline, Marker, Marker, &RunCtx) -> bool>(
    a_polys: &'a [MergedPoly],
    b_polys: &'a [MergedPoly],
    same_layer: bool,
    kin: &Kin,
    core: Core,
    zone: Zone,
    value: f64,
    dbu_to_um: f64,
    rule_id: &str,
    name_a: &str,
    name_b: &str,
    mode: SpaceMode,
    gate: &G,
    gap_outside: Option<(&TileMap, i64)>,
) -> Vec<((RegionKey, RegionKey), Violation)> {
    let half = dbu_to_um * 0.5;
    // The bound on the grid: a minimum rounds up, and every gap is then an integer
    // under it or not.  The one float reading below, the square metric, keeps half a
    // DBU of slack instead.
    let limit = Limit::at_least(value, dbu_to_um);
    // Each region keeps its DBU marker: a point *on* the shape, not its centroid - a
    // net-aware gate resolves the net by looking the marker up, and a ring's centroid
    // sits in its hole, where in GF180's DN.2b fixture an unrelated island sits.  A U's
    // vertex average sits in its opening just the same: FMD_QNC_Lumos's levelup draws a
    // U-shaped well round a well of another net, and NW.b1 read the U on that net in
    // every tile whose copy of the U had its average there.
    //
    // Whether a merged piece is real material or a shaving the merge left behind.  A
    // 45° wall is drawn with a one-nanometre chamfer at each corner, and rounding that
    // corner detaches the chamfer as a triangle of half a square nanometre touching the
    // body at a vertex.  The width checks want it - KLayout keeps the same feature and
    // reports the notch - but a *gap* of nothing to a shaving is not a spacing
    // violation, and reading it as one is five false positives each on LRES.2 and
    // PRES.2.  Nothing drawn is this small: a hundred square DBU is a ten-nanometre
    // square.
    struct Side<'a> {
        outline: Outline<'a>,
        lazy: LazyPoly<'a>,
        marker: Marker,
        material: bool,
        /// Its index in the tile's list, which is how the kinship index files it.
        index: usize,
    }
    let prep = |ms: &'a [MergedPoly]| -> Vec<Side<'a>> {
        ms.iter()
            .enumerate()
            .filter(|(_, m)| m.outer.len() >= 3)
            .map(|(index, m)| Side {
                outline: Outline::new(m),
                lazy: LazyPoly {
                    m,
                    dbu_to_um,
                    cell: std::cell::OnceCell::new(),
                },
                marker: crate::merge::inside_point(m),
                material: crate::merge::merged_area_dbu(m) >= SHAVING_DBU2,
                index,
            })
            .collect()
    };
    let tile_key = (
        core.x0.div_euclid(kin.tile as i64) as i32,
        core.y0.div_euclid(kin.tile as i64) as i32,
    );
    let assembled: Assembled = std::cell::RefCell::new(HashMap::new());
    let sa = prep(a_polys);
    let sb = if same_layer {
        Vec::new()
    } else {
        prep(b_polys)
    };
    let bs: &[Side] = if same_layer { &sa } else { &sb };
    // Which stitched region each copy is a piece of, and which regions of the two
    // layers share area somewhere.  Two pieces of one region have no space between
    // them, only the cut a tile made: a U cut across its arms by a tile line was two
    // shapes 1.2 µm apart in that tile and one notch everywhere else.  And a rule
    // about disjoint pairs is not about a piece of a shape against a piece of the
    // region it overlaps: the arm of that U against the part of its other arm on a
    // layer derived from it is the same notch, whatever tile cut the U in two.
    let ra: Vec<Option<usize>> = sa
        .iter()
        .map(|s| kin.region_a(s.outline.poly(), &core))
        .collect();
    let rb: Vec<Option<usize>> = if same_layer {
        Vec::new()
    } else {
        sb.iter()
            .map(|s| kin.region_b(s.outline.poly(), &core))
            .collect()
    };

    // The `related_by` region of each copy, when the rule names one.
    let by_of = |sides: &[Side]| -> Vec<Option<ByRegion>> {
        if kin.by.is_none() {
            return Vec::new();
        }
        sides
            .iter()
            .map(|s| kin.related_region(s.outline.poly()))
            .collect()
    };
    let by_a = by_of(&sa);
    let by_b = if same_layer { Vec::new() } else { by_of(&sb) };

    // What each copy's pair is known by: a report is one per pair of regions, and two
    // tiles seeing different pieces of the same pair name different gaps.  A region the
    // kinship index files has its id; a shape whole inside some core - the same copy
    // wherever it is seen - is known by a point of it.  Found once per copy: found per
    // pair, before the boxes had said whether the pair is near at all, it was a
    // representative point per pair of contacts in reach, ten times Cnt.b's time on a
    // million contacts.
    let key_of = |id: Option<usize>, m: &MergedPoly| match id {
        Some(id) => RegionKey::Id(id),
        None => {
            let (x, y) = representative_point(m);
            RegionKey::At(x.round() as i64, y.round() as i64)
        }
    };
    let ka_all: Vec<RegionKey> = sa
        .iter()
        .zip(&ra)
        .map(|(s, &id)| key_of(id, s.outline.poly()))
        .collect();
    let kb_all: Vec<RegionKey> = if same_layer {
        Vec::new()
    } else {
        sb.iter()
            .zip(&rb)
            .map(|(s, &id)| key_of(id, s.outline.poly()))
            .collect()
    };
    let mut out = Vec::new();
    let boxes = |sides: &[Side]| sides.iter().map(|s| s.outline.bbox).collect::<Vec<_>>();
    let near = if same_layer {
        pairs_within(&boxes(&sa), None, limit.dbu())
    } else {
        pairs_within(&boxes(&sa), Some(&boxes(&sb)), limit.dbu())
    };
    for (i, j) in near {
        let (a, b) = (&sa[i], &bs[j]);
        let (ia, ib) = (ra[i], if same_layer { ra[j] } else { rb[j] });
        if let (Some(ia), Some(ib)) = (ia, ib) {
            if same_layer && ia == ib {
                continue;
            }
            if !same_layer && !mode.overlapping && !mode.both && kin.overlapping.contains(&(ia, ib))
            {
                continue;
            }
        }
        if !by_a.is_empty() {
            let other = if same_layer { by_a[j] } else { by_b[j] };
            if by_a[i].is_some() && by_a[i] == other {
                continue;
            }
        }
        let (ka, kb) = (ka_all[i], if same_layer { ka_all[j] } else { kb_all[j] });
        let pair = if same_layer {
            (ka.min(kb), ka.max(kb))
        } else {
            (ka, kb)
        };
        // Two regions of one layer share no area: the merge made them one if they
        // did.  Asking anyway cast every vertex of each against the other's walls,
        // and was most of a same-layer spacing rule.
        let overlaps = !same_layer && regions_overlap(&a.outline, &b.outline);
        if !mode.both && overlaps != mode.overlapping {
            continue; // this rule is about the other kind of pair
        }
        let shaving = !a.material || !b.material;
        // The gap and the two points that measure it, in µm.
        let found: Option<Gap> = if mode.overlapping || (mode.both && overlaps) {
            // The pair shares area, so its closest approach is zero and meaningless.
            // Take the narrowest facing gap that is genuinely empty instead - or,
            // inward, the shallowest facing overlap that is genuinely material.
            let mut best: Option<ClosestPair> = None;
            for c in facing_pairs_i(&a.outline, &b.outline, limit.dbu(), mode.inward) {
                let (p, q) = (c.2, c.3);
                let (mx, my) = ((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5);
                let wrong = if mode.inward {
                    // An overlap has to be material of both, or the "facing" pair
                    // reaches across a notch in one of them.
                    !(crate::merge::point_in_merged(mx, my, a.outline.poly())
                        && crate::merge::point_in_merged(mx, my, b.outline.poly()))
                } else {
                    a_polys
                        .iter()
                        .chain(b_polys)
                        .any(|m| crate::merge::point_in_merged(mx, my, m))
                };
                if wrong {
                    continue; // another arm of one of the shapes lies in the gap
                }
                if best.is_none_or(|b| (c.0 as f64 / c.1 as f64) < (b.0 as f64 / b.1 as f64)) {
                    best = Some(c);
                }
            }
            best.map(|(num, den, p, q)| {
                (
                    (num as f64 / den as f64).sqrt() * dbu_to_um,
                    (p.0 * dbu_to_um, p.1 * dbu_to_um),
                    (q.0 * dbu_to_um, q.1 * dbu_to_um),
                )
            })
        } else if mode.square && !mode.corners {
            let (Some(pa), Some(pb)) = (a.lazy.poly(), b.lazy.poly()) else {
                continue;
            };
            let m = closest(pa, pb, half, true);
            if m.0 < half && (shaving || shares_boundary_run(pa, pb, half)) {
                continue;
            }
            (m.0 < value - half).then_some(m)
        } else {
            // A contact between two layers is a separation of *zero*, and reported:
            // two shapes meeting at a corner have a gap that happens to be nothing
            // wide, which is the worst spacing there is.  KLayout reads it that way
            // and this engine used to drop it, silently, wherever it occurred.
            //
            // Within one layer it is a gap of zero too, and KLayout reports it: two
            // wells meeting corner to corner merge into one self-touching shape, and
            // `space` marks the touch point.  This engine excluded the same-layer
            // case for a while, on the grounds that such a contact is a pinch and
            // belongs to the width checks; that reading cost 82 logical violations
            // across eighteen gf180mcu decks - the whole of what `nwell` and
            // `lvpwell` were missing on their well-spacing rules - and the pinch is
            // reported anyway, by whichever width rule covers the layer.
            //
            // A contact along a *run* is not a gap: two shapes drawn edge to edge
            // abut, with no space between them anywhere.  IHP's butted substrate
            // ties are exactly that by construction.  Only a contact at isolated
            // points is a separation of zero, whichever layers it is between.
            let approach = if mode.corners {
                closest_corner_approach(&a.outline, &b.outline, limit.dbu(), mode.square)
            } else {
                closest_approach(&a.outline, &b.outline, limit.dbu())
            };
            match approach {
                None => None,
                Some((0, _, p, q)) => {
                    if shaving
                        || mode.related
                        || (!mode.abutting && share_boundary_run(&a.outline, &b.outline))
                    {
                        None
                    } else {
                        Some((0.0, p, q))
                    }
                }
                Some((num, den, p, q)) => limit.broken_by_sq(num, den).then(|| {
                    let d = (num as f64 / den as f64).sqrt() * dbu_to_um;
                    (d, p, q)
                }),
            }
            .map(|(d, (px, py), (qx, qy))| {
                (
                    d,
                    (px * dbu_to_um, py * dbu_to_um),
                    (qx * dbu_to_um, qy * dbu_to_um),
                )
            })
        };
        let Some((min_dist, (ax, ay), (bx, by))) = found else {
            continue;
        };
        // Own the violation by the gap midpoint; mark the gap itself.  Owned
        // before the gate is asked: a run-gated rule assembles the pair's regions
        // across tiles to read a run the zone cut short, and every tile along a
        // long pair was assembling it for a gap only one of them names.
        let mx = (ax + bx) * 0.5;
        let my = (ay + by) * 0.5;
        if !core.owns(mx / dbu_to_um, my / dbu_to_um) {
            continue;
        }
        let ctx = RunCtx {
            zone,
            gap: (
                (ax / dbu_to_um, ay / dbu_to_um),
                (bx / dbu_to_um, by / dbu_to_um),
            ),
            kin,
            tile: tile_key,
            same_layer,
            ia: a.index,
            ib: b.index,
            cache: &assembled,
        };
        if !gate(&a.outline, &b.outline, a.marker, b.marker, &ctx) {
            continue;
        }
        // A gap lying wholly in the `gap_outside` layer is not the rule's: NW.b1 is
        // the width of PWell between two wells, and under a PWell block there is no
        // PWell to be too narrow.
        if let Some((map, tile)) = gap_outside {
            let (p, q) = (
                (ax / dbu_to_um, ay / dbu_to_um),
                (bx / dbu_to_um, by / dbu_to_um),
            );
            let (p, q) = match gap_side(p, q, a.outline.poly(), b.outline.poly()) {
                Some((sx, sy)) => ((p.0 + sx, p.1 + sy), (q.0 + sx, q.1 + sy)),
                None => (p, q),
            };
            if covered_by(p, q, &tiles_along(map, tile, p, q), tile) {
                continue;
            }
        }
        let (title, what) = if mode.inward {
            ("Minimum overlap violation", "overlap")
        } else {
            ("Minimum space violation", "space")
        };
        // The gap's two ends in a fixed order: one gap is one violation, and a rule
        // whose layers overlap - "space to wide metal", where a wide plate lies on
        // both - reads the gap between two such plates once from each side and
        // named the same segment backwards the second time, which the run's own
        // dedup then kept as two.
        let ((ax, ay), (bx, by)) = if (ax, ay) <= (bx, by) {
            ((ax, ay), (bx, by))
        } else {
            ((bx, by), (ax, ay))
        };
        out.push((
            pair,
            Violation::edge(
                rule_id,
                title,
                format!(
                    "{what} {:.4} µm < {:.2} µm between {} and {} at ({:.4}, {:.4})-({:.4}, {:.4}) µm",
                    min_dist, value, name_a, name_b, ax, ay, bx, by
                ),
                ax, ay, bx, by,
            ),
        ));
    }
    out
}

/// Tiled region-pair spacing over the cached merge.  A pair within `value` is
/// reported only if `gate(a, b, marker_a, marker_b)` holds, letting conditional spacing
/// rules add width / parallel-run / same-net conditions without duplicating the merge,
/// tiling and edge-distance work.
/// Depth of mutual penetration where two layers overlap - KLayout's `overlap` check.
/// The facing-edge scan of [`run_gated`] run inward: see [`facing_pairs_i`].
pub fn run_overlap(
    rule: &RuleDefinition,
    layout: &FlatLayout,
    dbu_to_um: f64,
    merged: &SharedCache,
) -> Vec<Violation> {
    let mode = SpaceMode {
        corners: false,
        overlapping: true,
        both: false,
        square: false,
        inward: true,
        abutting: false,
        related: false,
    };
    run_gated_with(
        rule,
        layout,
        dbu_to_um,
        merged,
        Some(mode),
        |_, _, _, _, _: &RunCtx| true,
    )
}

pub fn run_gated<G: Fn(&Outline, &Outline, Marker, Marker, &RunCtx) -> bool + Sync>(
    rule: &RuleDefinition,
    layout: &FlatLayout,
    dbu_to_um: f64,
    merged: &SharedCache,
    gate: G,
) -> Vec<Violation> {
    run_gated_with(rule, layout, dbu_to_um, merged, None, gate)
}

/// `forced` overrides what the `pairs` param would say, for a check that *is* a mode.
fn run_gated_with<G: Fn(&Outline, &Outline, Marker, Marker, &RunCtx) -> bool + Sync>(
    rule: &RuleDefinition,
    layout: &FlatLayout,
    dbu_to_um: f64,
    merged: &SharedCache,
    forced: Option<SpaceMode>,
    gate: G,
) -> Vec<Violation> {
    let layer_a = &rule.layers[0];
    let layer_b = rule.layers.get(1).unwrap_or(layer_a);
    let (al, ad) = (layer_a.gds_layer as i16, layer_a.gds_datatype as i16);
    let (bl, bd) = (layer_b.gds_layer as i16, layer_b.gds_datatype as i16);
    let same_layer = al == bl && ad == bd;

    println!(
        "[{}] Checking {} >= {:.2} µm between layer {} and {}",
        rule.id, rule.check, rule.value, layer_a.name, layer_b.name
    );

    merged.ensure(layout, al, ad);
    if !same_layer {
        merged.ensure(layout, bl, bd);
    }

    let value = rule.value;
    // Which pairs the rule is about.  `disjoint` (the default) is the ordinary reading:
    // two shapes that share no area, measured at their closest approach.  `overlapping`
    // is for a rule whose two shapes overlap *by definition* - GF180's S.PL.5b_MV asks
    // the space from a poly to the COMP it gates - where the closest approach is zero and
    // the gap meant is between facing edges elsewhere along the same two shapes.
    let (overlapping_pairs, both_pairs) = match rule.word("pairs") {
        Some("overlapping") => (true, false),
        Some("any") => (false, true),
        Some("disjoint") | None => (false, false),
        Some(other) => {
            eprintln!(
                "[{}] unknown pairs '{other}' — expected disjoint, overlapping or any; \
                 using disjoint",
                rule.id
            );
            (false, false)
        }
    };
    // `square` is KLayout's L-infinity metric, which a rule words as "must not fall
    // within a d x d square at the corner".  It separates *less* than euclidian, so the
    // default stays euclidian and only a rule that asks for it pays the wider net.
    let square = match rule.word("metric") {
        Some("square") => true,
        Some("euclidian") | None => false,
        Some(other) => {
            eprintln!(
                "[{}] unknown metric '{other}' — expected euclidian or square; \
                 using euclidian",
                rule.id
            );
            false
        }
    };
    // `abutting: report`: two shapes of the two layers drawn edge to edge are a space
    // of nothing.  IHP's Cnt.e reads an Activ against a gate contact's own edge that
    // way, and its KLayout deck reports the shared edge; the default leaves an
    // abutment alone, since a butted tie is drawn edge to edge by design and the
    // GF180 decks read every abutment as no gap.
    let (abutting, related) = match rule.word("abutting") {
        Some("report") => (true, false),
        Some("related") => (false, true),
        Some("ignore") | None => (false, false),
        Some(other) => {
            eprintln!(
                "[{}] unknown abutting '{other}' — expected report, ignore or related; \
                 using ignore",
                rule.id
            );
            (false, false)
        }
    };
    let mode = forced.unwrap_or(SpaceMode {
        corners: rule.word("facing") == Some("none"),
        overlapping: overlapping_pairs,
        both: both_pairs,
        square,
        inward: false,
        abutting,
        related,
    });
    let tile = merged.tile_dbu() as i64;
    let rid = rule.id.as_str();
    let name_a = layer_a.name.as_str();
    let name_b = layer_b.name.as_str();
    let kin_a = merged.kin(al, ad, false);
    let kin_b = (!same_layer).then(|| merged.kin(bl, bd, false));
    // `gap_outside`, a layer param: a pair whose whole gap lies in that layer is not
    // reported.  Ensured at the rule's reach, as every layer the rule names is.
    let gap_key = rule.num("gap_outside").map(|l| {
        let dt = rule.num("gap_outside_dt").unwrap_or(0.0);
        (l as i16, dt as i16)
    });
    if let Some((gl, gd)) = gap_key {
        merged.ensure(layout, gl, gd);
    }
    let gap_map_arc = gap_key.map(|(gl, gd)| merged.tiles(gl, gd));
    let gap_map = gap_map_arc.as_deref();
    // `related_by`, a layer param: two regions lying in one region of that layer are
    // related and no pair.  IHP's Gat.b1 is the space between the polys of two 3.3 V
    // transistors on different Activs; fingers on one Activ are Gat.b's.
    let by_key = rule.num("related_by").map(|l| {
        let dt = rule.num("related_by_dt").unwrap_or(0.0);
        (l as i16, dt as i16)
    });
    if let Some((rl, rd)) = by_key {
        merged.ensure(layout, rl, rd);
    }
    let by_arc = by_key.map(|(rl, rd)| (merged.tiles(rl, rd), merged.kin(rl, rd, false)));
    // The zone a tile's copies are exact in: its core grown by the layers' halo.  A
    // copy is the whole shape, but past the zone it may be wrong - a difference layer
    // built in the tile has its subtrahend only within reach - so a gate reading along
    // the walls reads within the zone alone.
    let zone_halo = merged.halo_dbu(al, ad).min(merged.halo_dbu(bl, bd)) as i64;
    let map_a_arc = merged.tiles(al, ad);
    let map_a = &*map_a_arc;
    let map_b_arc = if same_layer {
        map_a_arc.clone()
    } else {
        merged.tiles(bl, bd)
    };
    let map_b = &*map_b_arc;

    // Every spacing violation has an `a`-region within the halo of the tile that
    // owns its gap, so that tile is an `a` key — iterating `a`'s tiles covers all
    // pairs, and the core filter deduplicates.
    let keys: Vec<(i32, i32)> = map_a.keys().copied().collect();
    let empty: Vec<MergedPoly> = Vec::new();
    let kin = Kin::of(
        (map_a, kin_a),
        kin_b.map(|k| (map_b, k)),
        by_arc.as_ref().map(|(m, k)| (&**m, k.clone())),
        tile as i32,
        mode.related,
    );
    let reports: Vec<((RegionKey, RegionKey), Violation)> = keys
        .par_iter()
        .flat_map_iter(|&(tx, ty)| {
            let core = Core {
                x0: tx as i64 * tile,
                y0: ty as i64 * tile,
                x1: (tx as i64 + 1) * tile,
                y1: (ty as i64 + 1) * tile,
            };
            let a_polys = &map_a[&(tx, ty)];
            let b_polys = map_b.get(&(tx, ty)).map(|t| &**t).unwrap_or(&empty);
            let gap_polys = gap_map.map(|m| (m, tile));
            let zone = (
                core.x0 - zone_halo,
                core.y0 - zone_halo,
                core.x1 + zone_halo,
                core.y1 + zone_halo,
            );
            check_tile(
                a_polys, b_polys, same_layer, &kin, core, zone, value, dbu_to_um, rid, name_a,
                name_b, mode, &gate, gap_polys,
            )
            .into_iter()
        })
        .collect::<Vec<_>>();
    // One report per pair of regions.  A pair of stitched regions is one violation,
    // read within one tile at its closest approach; where the pair spans tiles, the
    // tile cutting it sees a piece facing the other at another gap and named a second
    // marker - a SalBlock U round a TRANS was two at tile 20 and one at 100.  The
    // reports of one pair keep the lowest, then leftmost, wherever it was read.
    let lower = |a: &Violation, b: &Violation| {
        let m = |v: &Violation| match v.geometry {
            crate::violation::ViolationGeometry::Edge { x1, y1, x2, y2 } => {
                ((y1 + y2) * 0.5, (x1 + x2) * 0.5)
            }
            crate::violation::ViolationGeometry::Point { x, y } => (y, x),
            crate::violation::ViolationGeometry::None => (0.0, 0.0),
        };
        m(a) < m(b)
    };
    let mut by_pair: HashMap<(RegionKey, RegionKey), Violation> = HashMap::new();
    for (key, v) in reports {
        match by_pair.get(&key) {
            Some(have) if !lower(&v, have) => {}
            _ => {
                by_pair.insert(key, v);
            }
        }
    }
    by_pair.into_values().collect()
}

/// The notches of one region that lie between two of its pieces in a tile: the gap
/// between facing walls of two copies the tile holds apart, which the stitcher knows
/// for one region.  A tile's copy of a drawn layer is the merge of the shapes reaching
/// its zone, so a shape whose parts join beyond the zone is several polygons there: a
/// ring with a slit cut through one wall is, in the tile of the slit, the two halves of
/// that wall, each a polygon of its own, 0.005 apart.  The width scan reads a notch
/// within one polygon and finds none in either; the spacing scan reads pairs of
/// polygons and passes over two of one region, since what lies between two pieces of a
/// shape is a notch and not a space.  The notch between pieces is read here, as the
/// spacing scan reads a pair - the closest approach - kept where the two walls run
/// alongside, which is what the scan within one polygon reports, and owned by the low
/// end of the stretch they share, the point the scan owns the same notch by in a tile
/// that holds the shape whole.  A gap of nothing is the seam a cut left, not a notch.
#[allow(clippy::too_many_arguments)]
pub fn piece_notches(
    rule: &RuleDefinition,
    layout: &FlatLayout,
    dbu_to_um: f64,
    merged: &SharedCache,
    key: (i16, i16),
    lname: &str,
    limit: Limit,
    bent: bool,
    min_run: i64,
    facing: Option<Axis>,
) -> Vec<Violation> {
    let (gl, gd) = key;
    merged.ensure(layout, gl, gd);
    let tile = merged.tile_dbu() as i64;
    let regions = merged.kin(gl, gd, false);
    let map_arc = merged.tiles(gl, gd);
    let map = &*map_arc;
    let kin = Kin::of((map, regions), None, None, tile as i32, false);
    let (rid, limit_um) = (rule.id.as_str(), rule.value);
    map.par_iter()
        .filter(|(_, polys)| polys.len() > 1)
        .flat_map_iter(|(&(tx, ty), polys)| {
            let core = Core {
                x0: tx as i64 * tile,
                y0: ty as i64 * tile,
                x1: (tx as i64 + 1) * tile,
                y1: (ty as i64 + 1) * tile,
            };
            let mut out = Vec::new();
            // Only copies that are pieces of a region other copies of the tile can be
            // pieces of: a copy whole inside the core is looked up as none.
            let sides: Vec<(Outline, usize)> = polys
                .iter()
                .filter(|m| m.outer.len() >= 3)
                .filter_map(|m| kin.region_a(m, &core).map(|r| (Outline::new(m), r)))
                .collect();
            let boxes: Vec<_> = sides.iter().map(|(o, _)| o.bbox).collect();
            for (i, j) in pairs_within(&boxes, None, limit.dbu()) {
                let ((a, ra), (b, rb)) = (&sides[i], &sides[j]);
                if ra != rb {
                    continue;
                }
                let Some(((num, den, p, q), sa, sb)) = closest_approach_segs(a, b, limit.dbu())
                else {
                    continue;
                };
                if num == 0 || !limit.broken_by_sq(num, den) {
                    continue;
                }
                let Some(run) = shared_run(sa, sb) else {
                    continue; // a corner or an end, which a notch does not read
                };
                let (vertical, horizontal) = (sa.0.0 == sa.1.0, sa.0.1 == sa.1.1);
                let axis = vertical || horizontal;
                if (bent && axis) || run <= min_run as f64 {
                    continue;
                }
                // Walls facing across x are vertical, across y horizontal.
                match facing {
                    Some(Axis::X) if !vertical => continue,
                    Some(Axis::Y) if !horizontal => continue,
                    _ => {}
                }
                let (mx, my) = ((p.0 + q.0) * 0.5, (p.1 + q.1) * 0.5);
                if !core.owns_from(mx, my) {
                    continue;
                }
                // A third piece lying in the gap makes it two notches, read against
                // that piece.
                if polys
                    .iter()
                    .any(|m| crate::merge::point_in_merged(mx, my, m))
                {
                    continue;
                }
                let g = (num as f64 / den as f64).sqrt() * dbu_to_um;
                let (x1, y1, x2, y2) = (
                    p.0 * dbu_to_um,
                    p.1 * dbu_to_um,
                    q.0 * dbu_to_um,
                    q.1 * dbu_to_um,
                );
                out.push(Violation::edge(
                    rid,
                    "Minimum notch violation",
                    format!(
                        "{lname}: notch {g:.4} µm < {limit_um:.2} µm at \
                         ({x1:.4}, {y1:.4})-({x2:.4}, {y2:.4}) µm"
                    ),
                    x1,
                    y1,
                    x2,
                    y2,
                ));
            }
            out
        })
        .collect()
}

/// What a space report's pair of regions is known by: the kinship index's id for a
/// region it files, a point of the shape for one whole inside some core.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum RegionKey {
    Id(usize),
    At(i64, i64),
}

/// Whether the segment `p`-`q` (DBU) lies wholly inside the merged polygons: cut at
/// every crossing of a polygon edge, and every piece's midpoint inside one of them.
/// The pieces of every tile the segment from `p` to `q` touches, tile lines included:
/// a layer built per tile (a difference) keeps its pieces cut at the core lines, and a
/// gap on or across one lies in the pieces of both sides.
fn tiles_along(map: &TileMap, tile: i64, p: (f64, f64), q: (f64, f64)) -> Vec<&MergedPoly> {
    let t = tile as f64;
    let span = |a: f64, b: f64| {
        let (lo, hi) = (a.min(b), a.max(b));
        let first = (lo / t).floor() as i32 - i32::from(lo == (lo / t).floor() * t);
        (first, (hi / t).floor() as i32)
    };
    let (x0, x1) = span(p.0, q.0);
    let (y0, y1) = span(p.1, q.1);
    let mut out = Vec::new();
    for tx in x0..=x1 {
        for ty in y0..=y1 {
            if let Some(polys) = map.get(&(tx, ty)) {
                out.extend(polys.iter());
            }
        }
    }
    out
}

/// Half a DBU across the gap segment from `p` (on `a`) to `q` (on `b`), towards the
/// side the gap lies on: the side where the moved segment still runs from `a` to `b`.
/// A segment along the end of two facing walls lies on the wall of a layer filling the
/// gap flush, and of one with the gap as its hole: which side of it the gap is on tells
/// the two apart.  `None` for a gap from corner to corner.
fn gap_side(p: (f64, f64), q: (f64, f64), a: &MergedPoly, b: &MergedPoly) -> Option<(f64, f64)> {
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let len = dx.hypot(dy);
    if len == 0.0 {
        return None;
    }
    let n = (-dy / len * 0.5, dx / len * 0.5);
    [n, (-n.0, -n.1)].into_iter().find(|&(sx, sy)| {
        crate::merge::point_in_or_on_merged(p.0 + sx, p.1 + sy, a)
            && crate::merge::point_in_or_on_merged(q.0 + sx, q.1 + sy, b)
    })
}

/// Whether the segment from `p` to `q` lies in the union of `polys`.  A wall is not in
/// it - a gap running along the layer's edge lies outside it - but a tile line is:
/// pieces cut there meet on it, and the line between them is covered.
fn covered_by(p: (f64, f64), q: (f64, f64), polys: &[&MergedPoly], tile: i64) -> bool {
    let t = tile as f64;
    let on_line = |v: f64| v == (v / t).floor() * t;
    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
    let mut ts: Vec<f64> = vec![0.0, 1.0];
    for m in polys {
        for ring in m.rings() {
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                let (ex, ey) = (b.x as f64 - a.x as f64, b.y as f64 - a.y as f64);
                let den = dx * ey - dy * ex;
                if den == 0.0 {
                    continue; // parallel: no crossing, and along it the pieces decide
                }
                let (wx, wy) = (a.x as f64 - p.0, a.y as f64 - p.1);
                let t = (wx * ey - wy * ex) / den;
                let u = (wx * dy - wy * dx) / den;
                if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                    ts.push(t);
                }
            }
        }
    }
    ts.sort_by(|a, b| a.total_cmp(b));
    ts.windows(2).all(|w| {
        if w[1] - w[0] <= 0.0 {
            return true;
        }
        let t = (w[0] + w[1]) * 0.5;
        let (x, y) = (p.0 + dx * t, p.1 + dy * t);
        let inside = |x: f64, y: f64| {
            polys
                .iter()
                .any(|m| crate::merge::point_inside_merged(x, y, m))
        };
        if inside(x, y) {
            return true;
        }
        // On a tile line the point may sit on the cut between two pieces, or on a wall
        // of the layer drawn there: the layer lies on both sides of a cut only.
        let (on_x, on_y) = (on_line(x), on_line(y));
        (on_x || on_y)
            && [-0.5, 0.5].iter().all(|&dx| {
                [-0.5, 0.5].iter().all(|&dy| {
                    inside(
                        x + if on_x { dx } else { 0.0 },
                        y + if on_y { dy } else { 0.0 },
                    )
                })
            })
    })
}

/// A region assembled within a box, shared by every pair that asks for it.
pub type Within = Option<Arc<Vec<MergedPoly>>>;
/// The regions assembled for a tile's gates, by side, copy and box.
type Assembled = std::cell::RefCell<HashMap<(bool, usize, Zone), Arc<Vec<MergedPoly>>>>;

/// What a gate reading along the walls of a pair gets besides the pair: the zone the
/// tile's copies are exact in, and the pair's regions assembled past it on request.
pub struct RunCtx<'c> {
    /// The tile's core grown by the layers' halo: a copy is exact within it, and the
    /// merged region it is a piece of may be missing shapes beyond it.
    pub zone: Zone,
    /// The measured gap's endpoints in DBU, before marker ordering. Conditions on
    /// the gap (such as via end-cap coverage) must read these same endpoints.
    pub gap: (Marker, Marker),
    kin: &'c Kin<'c>,
    tile: (i32, i32),
    same_layer: bool,
    ia: usize,
    ib: usize,
    cache: &'c Assembled,
}

impl RunCtx<'_> {
    /// Whether a copy's box reaches the zone's edge: past it the region it belongs to
    /// may carry on, unseen by this tile.
    pub fn cut(&self, o: &Outline) -> bool {
        let (x0, y0, x1, y1) = o.bbox;
        x0 <= self.zone.0 || y0 <= self.zone.1 || x1 >= self.zone.2 || y1 >= self.zone.3
    }

    /// The pair's regions within `bx`, assembled from the cores of every tile the box
    /// touches - exact in the box, cut at its edge - for a reading the zone cut short:
    /// a run of 50 µm read in a 20 µm tile.  `None` for a copy lying whole inside the
    /// core, which the tile sees entire.  Cached per copy and box, since a long line
    /// has many pairs.
    pub fn within(&self, bx: Zone) -> (Within, Within) {
        let get = |side_b: bool, idx: usize| -> Within {
            let key = (side_b, idx, bx);
            if let Some(v) = self.cache.borrow().get(&key) {
                return Some(v.clone());
            }
            let l = if side_b && !self.same_layer {
                self.kin.b.as_ref()?
            } else {
                &self.kin.a
            };
            let polys = region_within(l, self.kin.tile, self.tile, idx, bx)?;
            let v = Arc::new(polys);
            self.cache.borrow_mut().insert(key, v.clone());
            Some(v)
        };
        (get(false, self.ia), get(true, self.ib))
    }
}

/// The region the `idx`-th polygon of tile `key` is a piece of, within `bx`: the
/// region's pieces in every tile the box touches, each cut to its core and the box,
/// unioned.  `None` when the polygon is not filed - a shape whole inside the core.
fn region_within(
    l: &Labeled,
    tile: i32,
    key: (i32, i32),
    idx: usize,
    bx: Zone,
) -> Option<Vec<MergedPoly>> {
    let t = tile as i64;
    let (x0, y0, x1, y1) = bx;
    let filed = l
        .regions
        .by_tile
        .get(&key)
        .and_then(|ps| ps.iter().find(|&&(i, _)| i == idx).map(|&(_, r)| r));
    let region = match filed {
        Some(r) => r,
        None => {
            // A copy with no core part here - a shape in the halo - is filed by the
            // tile a point of it lies in, or is whole inside that tile's core, exact
            // there as it is.
            let m = &l.map[&key][idx];
            let (px, py) = crate::merge::inside_point(m);
            let k2 = (
                (px / t as f64).floor() as i32,
                (py / t as f64).floor() as i32,
            );
            let polys = l.map.get(&k2)?;
            let hit = l.regions.by_tile.get(&k2).and_then(|pieces| {
                l.grids
                    .get(&k2)?
                    .at(px.round() as i32, py.round() as i32)
                    .iter()
                    .map(|&h| pieces[h as usize])
                    .find(|&(i, _)| crate::merge::point_in_merged(px, py, &polys[i]))
                    .map(|(_, r)| r)
            });
            match hit {
                Some(r) => r,
                None => {
                    let whole = polys
                        .iter()
                        .find(|p| crate::merge::point_in_merged(px, py, p))?;
                    return Some(crate::merge::clip_to_box(
                        vec![whole.clone()],
                        x0,
                        y0,
                        x1,
                        y1,
                    ));
                }
            }
        }
    };
    let mut block: Vec<MergedPoly> = Vec::new();
    for ty in y0.div_euclid(t)..=(y1.max(y0 + 1) - 1).div_euclid(t) {
        for tx in x0.div_euclid(t)..=(x1.max(x0 + 1) - 1).div_euclid(t) {
            let k = (tx as i32, ty as i32);
            let Some(pieces) = l.regions.by_tile.get(&k) else {
                continue;
            };
            let polys = &l.map[&k];
            let (cx0, cy0) = (tx * t, ty * t);
            let (cx1, cy1) = (cx0 + t, cy0 + t);
            let own: Vec<MergedPoly> = pieces
                .iter()
                .filter(|&&(_, r)| r == region)
                .map(|&(i, _)| polys[i].clone())
                .collect();
            block.extend(crate::merge::clip_to_box(
                own,
                cx0.max(x0),
                cy0.max(y0),
                cx1.min(x1),
                cy1.min(y1),
            ));
        }
    }
    Some(crate::merge::union_pieces(block))
}

/// The regions of the two layers of a spacing rule, and which of them share area:
/// what a tile's copy of a shape belongs to, beyond what the tile can see of it.
pub struct Kin<'a> {
    a: Labeled<'a>,
    b: Option<Labeled<'a>>,
    tile: i32,
    /// Pairs of regions, one of each layer, that overlap somewhere.
    overlapping: HashSet<(usize, usize)>,
    /// `related_by`: two regions lying in one region of this layer are related.
    by: Option<Labeled<'a>>,
}

/// A layer's stitched regions, as the region of each core piece by its index in the
/// tile's list, and per tile the pieces filed by their boxes: the piece a point lies
/// in is found among the few whose box holds it, not by asking every piece of the
/// tile - which, for every copy in the tile, was the square of a contact layer's tile.
/// The polygons stay in the map they came from; a second copy of half a million
/// contacts, freed again after every rule, was most of a spacing rule's time.
struct Labeled<'a> {
    map: &'a TileMap,
    regions: Arc<crate::merge::IndexedRegions>,
    grids: HashMap<(i32, i32), crate::merge::CellGrid>,
}

impl<'a> Labeled<'a> {
    fn of(map: &'a TileMap, regions: Arc<crate::merge::IndexedRegions>, tile: i32) -> Labeled<'a> {
        let grids = regions
            .by_tile
            .par_iter()
            .map(|(k, pieces)| {
                // Boxes held to the tile: a point looked up here lies in it, and a
                // ring round the chip would otherwise be filed in every cell of the chip.
                let (x0, y0) = (k.0.saturating_mul(tile), k.1.saturating_mul(tile));
                let (x1, y1) = (x0.saturating_add(tile), y0.saturating_add(tile));
                let polys = &map[k];
                let boxes: Vec<_> = pieces
                    .iter()
                    .map(|&(i, _)| {
                        let b = poly_bbox(&polys[i]);
                        (b.0.max(x0), b.1.max(y0), b.2.min(x1), b.3.min(y1))
                    })
                    .collect();
                (*k, crate::merge::CellGrid::new(x0, y0, tile, &boxes))
            })
            .collect();
        Labeled {
            map,
            regions,
            grids,
        }
    }

    /// The core pieces of one tile: each polygon with its region.
    fn pieces(&self, k: &(i32, i32)) -> impl Iterator<Item = (&MergedPoly, usize)> {
        let polys = &self.map[k];
        self.regions
            .by_tile
            .get(k)
            .into_iter()
            .flatten()
            .map(move |&(i, r)| (&polys[i], r))
    }
}

impl<'a> Kin<'a> {
    fn of(
        (map_a, kin_a): (&'a TileMap, Arc<crate::merge::IndexedRegions>),
        b: Option<(&'a TileMap, Arc<crate::merge::IndexedRegions>)>,
        by: Option<(&'a TileMap, Arc<crate::merge::IndexedRegions>)>,
        tile: i32,
        touching: bool,
    ) -> Kin<'a> {
        let a = Labeled::of(map_a, kin_a, tile);
        let b = b.map(|(m, k)| Labeled::of(m, k, tile));
        let by = by.map(|(m, k)| Labeled::of(m, k, tile));
        // Which regions share area - or, for `abutting: related`, touch anywhere:
        // every core piece of `a` against every core piece of `b` in the same tile,
        // by the boxes first.
        let overlapping: HashSet<(usize, usize)> = match &b {
            None => HashSet::new(),
            Some(b) => a
                .regions
                .by_tile
                .par_iter()
                .flat_map_iter(|(k, _)| {
                    let mut found = Vec::new();
                    if b.regions.by_tile.contains_key(k) {
                        let oa: Vec<(Outline, usize)> =
                            a.pieces(k).map(|(m, r)| (Outline::new(m), r)).collect();
                        let ob: Vec<(Outline, usize)> =
                            b.pieces(k).map(|(m, r)| (Outline::new(m), r)).collect();
                        let boxes = |o: &[(Outline, usize)]| -> Vec<_> {
                            o.iter().map(|(x, _)| x.bbox).collect()
                        };
                        for (i, j) in pairs_within(&boxes(&oa), Some(&boxes(&ob)), 1) {
                            let ((x, ra), (y, rb)) = (&oa[i], &ob[j]);
                            if if touching {
                                regions_interact(x, y)
                            } else {
                                regions_overlap(x, y)
                            } {
                                found.push((*ra, *rb));
                            }
                        }
                    }
                    found.into_iter()
                })
                .collect(),
        };
        Kin {
            a,
            b,
            tile,
            overlapping,
            by,
        }
    }

    /// The `related_by` region a copy lies in, looked up at a point inside it - which
    /// every copy is, whole inside some core or not: the stitched region is the same
    /// in every tile, so the answer does not depend on which tile asks.
    fn related_region(&self, m: &MergedPoly) -> Option<ByRegion> {
        let by = self.by.as_ref()?;
        let (px, py) = crate::merge::inside_point(m);
        if let Some(r) = region_at(by, px, py, self.tile) {
            return Some(ByRegion::Filed(r));
        }
        // Not filed: a shape whole inside the core of the tile holding the point, one
        // region of its own, known by its place in that tile's list.
        let t = self.tile as i64;
        let key = (
            (px / t as f64).floor() as i32,
            (py / t as f64).floor() as i32,
        );
        let (x0, y0) = (key.0 as i64 * t, key.1 as i64 * t);
        let polys = by.map.get(&key)?;
        polys
            .iter()
            .position(|q| {
                let b = poly_bbox(q);
                b.0 as i64 > x0
                    && b.1 as i64 > y0
                    && (b.2 as i64) < x0 + t
                    && (b.3 as i64) < y0 + t
                    && (b.0 as f64) <= px
                    && px <= b.2 as f64
                    && (b.1 as f64) <= py
                    && py <= b.3 as f64
                    && crate::merge::point_in_merged(px, py, q)
            })
            .map(|i| ByRegion::Whole(key, i))
    }

    /// The region a copy of `a` is a piece of, if any core piece of it can be found:
    /// the copy itself where it has a core part, else the piece holding a point of it.
    /// A copy strictly inside the core of the tile reading it is a whole shape the
    /// tile sees entire, along with whatever it overlaps: it has no kin the tile
    /// cannot see, and is not looked up - which, on a contact layer, is nearly every
    /// copy.
    fn region_a(&self, m: &MergedPoly, core: &Core) -> Option<usize> {
        region_in(&self.a, m, self.tile, core)
    }

    fn region_b(&self, m: &MergedPoly, core: &Core) -> Option<usize> {
        self.b
            .as_ref()
            .and_then(|b| region_in(b, m, self.tile, core))
    }
}

fn region_in(l: &Labeled, m: &MergedPoly, tile: i32, core: &Core) -> Option<usize> {
    let b = poly_bbox(m);
    if b.0 as i64 > core.x0
        && b.1 as i64 > core.y0
        && (b.2 as i64) < core.x1
        && (b.3 as i64) < core.y1
    {
        return None;
    }
    let (px, py) = crate::merge::inside_point(m);
    region_at(l, px, py, tile)
}

/// A region of a `related_by` layer: a stitched one, or a shape whole inside a core.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ByRegion {
    Filed(usize),
    Whole((i32, i32), usize),
}

/// The stitched region of `l` holding the point, if any.
fn region_at(l: &Labeled, px: f64, py: f64, tile: i32) -> Option<usize> {
    let key = (
        (px / tile as f64).floor() as i32,
        (py / tile as f64).floor() as i32,
    );
    let pieces = l.regions.by_tile.get(&key)?;
    let polys = &l.map[&key];
    l.grids[&key]
        .at(px.round() as i32, py.round() as i32)
        .iter()
        .map(|&h| pieces[h as usize])
        .find(|&(i, _)| crate::merge::point_in_merged(px, py, &polys[i]))
        .map(|(_, r)| r)
}

// ===========================================================================
// Directional extension engine.
//
// For each `layers[0]` (cover) region that overlaps a `layers[1]` (target) region, the
// cover must extend at least `value` beyond the target's two **long** edges — i.e. in
// the target's *width* (short-axis) direction.  The target's ends (short edges) are
// exempt, since it legitimately runs out past the cover there.  Exact for the
// axis-aligned rectangles this targets (a SalBlock placed across a long Activ/GatPoly).
// ===========================================================================

// ===========================================================================
// Bounding-box extent engine.
//
// Per merged region, takes one of its two bounding-box sides — the short side
// (`long = false`, the feature *width*) or the long side (`long = true`, the
// *length*) — and reports the region when `viol(extent_dbu)` holds.  Exact for the
// axis-aligned rectangles that make up contact bars; used by the `min_dim`/`max_dim`
// (width) and `min_length`/`max_length` checks.  Unlike the facing-wall width scan,
// this never confuses a bar's length for its width.
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;

    /// `pairs_within` against the nested loop it replaces, on boxes drawn to catch a
    /// sweep out: many starting at one x, touching and overlapping, a wide one across
    /// all the others, at the kinship index's reach of 1 and a spacing rule's of 50.
    #[test]
    fn pairs_within_is_the_nested_loop() {
        // A fixed linear congruential sequence: the same boxes every run.
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |n: i64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % n as u64) as i64
        };
        let mut draw = |count: usize| {
            let mut boxes: Vec<(i64, i64, i64, i64)> = (0..count)
                .map(|_| {
                    // On a coarse grid, so that starts coincide and walls touch.
                    let (x, y) = (next(40) * 25, next(40) * 25);
                    (x, y, x + 1 + next(4) * 25, y + 1 + next(4) * 25)
                })
                .collect();
            boxes.push((-500, 300, 2000, 320));
            boxes
        };
        let (a, b) = (draw(300), draw(200));
        for limit in [1, 50] {
            let near = |xs: &[(i64, i64, i64, i64)], i: usize, p: &(i64, i64, i64, i64)| {
                xs.iter()
                    .enumerate()
                    .filter(|(_, q)| boxes_within(*p, **q, limit))
                    .map(|(j, _)| (i, j))
                    .collect::<Vec<_>>()
            };
            let same: Vec<_> = a
                .iter()
                .enumerate()
                .flat_map(|(i, p)| near(&a, i, p).into_iter().filter(|&(i, j)| j > i))
                .collect();
            let cross: Vec<_> = a
                .iter()
                .enumerate()
                .flat_map(|(i, p)| near(&b, i, p))
                .collect();
            assert!(!same.is_empty() && !cross.is_empty());
            assert_eq!(pairs_within(&a, None, limit), same, "one layer at {limit}");
            assert_eq!(pairs_within(&a, Some(&b), limit), cross, "two at {limit}");
        }
        assert!(pairs_within(&[], None, 50).is_empty());
        assert!(pairs_within(&a, Some(&[]), 50).is_empty());
    }

    /// The square metric is L-infinity, so a purely diagonal separation reads as the
    /// larger of the two axis distances and not the hypotenuse. Two collinear-facing
    /// points 3 across and 4 up are 5 apart euclidian and 4 apart here — which is the
    /// whole reason a rule worded as a square at a corner has to ask for it.
    #[test]
    fn square_metric_is_the_larger_axis_distance() {
        let (d, _, _) = seg_seg_closest_square((0.0, 0.0), (0.0, 0.0), (3.0, 4.0), (3.0, 4.0));
        assert!((d - 4.0).abs() < 1e-9, "expected 4, got {d}");
        let (e, _, _) = segment_closest_points(0.0, 0.0, 0.0, 0.0, 3.0, 4.0, 3.0, 4.0);
        assert!(
            (e - 5.0).abs() < 1e-9,
            "euclidian should still be 5, got {e}"
        );
    }

    /// The minimum sits on the `|dx| = |dy|` fold, not at the euclidian closest approach,
    /// and that is the case the fold-vertex search exists for. Two parallel 45° walls
    /// offset by 6 in y are 4.243 apart euclidian; the largest square that fits between
    /// them has side 3, reached by sliding along both until the axis distances match.
    #[test]
    fn square_metric_measures_across_the_diagonal_fold() {
        let a = ((0.0, 0.0), (4.0, 4.0));
        let b = ((0.0, 6.0), (4.0, 10.0));
        let (d, pa, pb) = seg_seg_closest_square(a.0, a.1, b.0, b.1);
        assert!((d - 3.0).abs() < 1e-9, "expected 3, got {d}");
        // Both axis distances equal the result: that is what being on the fold means.
        assert!((pa.0 - pb.0).abs() - 3.0 < 1e-9 && (pa.1 - pb.1).abs() - 3.0 < 1e-9);
        let (e, _, _) = segment_closest_points(0.0, 0.0, 4.0, 4.0, 0.0, 6.0, 4.0, 10.0);
        assert!(
            (e - 6.0 / 2f64.sqrt()).abs() < 1e-9,
            "euclidian is 4.243, got {e}"
        );
    }
}
