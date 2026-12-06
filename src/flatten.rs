// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hierarchy flattening: convert a GDS cell tree into a `FlatLayout` of
//! `GdsBoundary` elements by resolving all `GdsStructRef` and `GdsArrayRef`
//! references and applying the accumulated coordinate transformation.

use crate::layout::FlatLayout;
use gds21::{GdsElement, GdsLibrary, GdsPath, GdsPoint, GdsStrans, GdsStruct};
use std::collections::{HashMap, HashSet};

/// Layers to keep while flattening: `None` keeps everything; `Some(set)` keeps
/// only the listed `(layer, datatype)` pairs, so a deck that touches a handful of
/// layers doesn't instantiate the entire (possibly enormous) hierarchy.
type Needed<'a> = Option<&'a HashSet<(i16, i16)>>;

#[inline]
fn wanted(needed: Needed, layer: i16, datatype: i16) -> bool {
    needed.is_none_or(|n| n.contains(&(layer, datatype)))
}

/// Affine transform represented as a 2×2 linear matrix plus a translation.
/// Encodes the composition of magnification, x-axis reflection, and
/// counter-clockwise rotation that GDS transformations allow.
struct Transform {
    /// [ [a00, a01], [a10, a11] ] — linear (rotation/reflection/scale) part
    a: [[f64; 2]; 2],
    /// Translation in database units (DBU)
    tx: f64,
    ty: f64,
}

impl Transform {
    fn identity() -> Self {
        Transform {
            a: [[1.0, 0.0], [0.0, 1.0]],
            tx: 0.0,
            ty: 0.0,
        }
    }

    /// Build from an optional `GdsStrans` and a translation (tx, ty) in DBU.
    ///
    /// GDS transformation order (per spec):
    ///   1. Magnification
    ///   2. Reflection about x-axis (negate y)
    ///   3. Rotation CCW by `angle` degrees
    ///   4. Translation
    fn from_strans(strans: Option<&GdsStrans>, tx: i32, ty: i32) -> Self {
        let mag = strans.and_then(|s| s.mag).unwrap_or(1.0);
        let angle = strans.and_then(|s| s.angle).unwrap_or(0.0);
        let reflect_x = strans.map(|s| s.reflected).unwrap_or(false);

        let rad = angle.to_radians();
        let (sin_a, cos_a) = rad.sin_cos();
        let ry = if reflect_x { -1.0_f64 } else { 1.0_f64 };

        // Column vectors after applying (mag → reflect → rotate):
        //   e₁ = [1,0] → mag·[cos, sin]
        //   e₂ = [0,1] → mag·ry·[−sin, cos]  (ry flips y before rotation)
        Transform {
            a: [
                [mag * cos_a, -mag * ry * sin_a],
                [mag * sin_a, mag * ry * cos_a],
            ],
            tx: tx as f64,
            ty: ty as f64,
        }
    }

    /// Apply this transform to a single DBU point.
    fn apply(&self, x: i32, y: i32) -> GdsPoint {
        let xf = x as f64;
        let yf = y as f64;
        GdsPoint {
            x: (self.a[0][0] * xf + self.a[0][1] * yf + self.tx).round() as i32,
            y: (self.a[1][0] * xf + self.a[1][1] * yf + self.ty).round() as i32,
        }
    }

    /// Compose: `self` is the outer (parent) transform, `inner` is the child.
    /// Returns T such that `T.apply(p) == self.apply(inner.apply(p))`.
    fn compose(&self, inner: &Transform) -> Transform {
        // T(p) = A_self · (A_inner · p + t_inner) + t_self
        //      = (A_self · A_inner) · p + (A_self · t_inner + t_self)
        let a = [
            [
                self.a[0][0] * inner.a[0][0] + self.a[0][1] * inner.a[1][0],
                self.a[0][0] * inner.a[0][1] + self.a[0][1] * inner.a[1][1],
            ],
            [
                self.a[1][0] * inner.a[0][0] + self.a[1][1] * inner.a[1][0],
                self.a[1][0] * inner.a[0][1] + self.a[1][1] * inner.a[1][1],
            ],
        ];
        let tx = self.a[0][0] * inner.tx + self.a[0][1] * inner.ty + self.tx;
        let ty = self.a[1][0] * inner.tx + self.a[1][1] * inner.ty + self.ty;
        Transform { a, tx, ty }
    }
}

/// The bounding box of a cell's own geometry and of everything it instantiates, in
/// the cell's coordinates, over every layer.  Memoised per cell.
fn cell_bbox(
    cell_name: &str,
    cell_map: &HashMap<&str, &GdsStruct>,
    memo: &mut HashMap<String, Option<(i64, i64, i64, i64)>>,
    depth: u32,
) -> Option<(i64, i64, i64, i64)> {
    if let Some(b) = memo.get(cell_name) {
        return *b;
    }
    let mut bb: Option<(i64, i64, i64, i64)> = None;
    let mut grow = |x0: i64, y0: i64, x1: i64, y1: i64| {
        bb = Some(match bb {
            None => (x0, y0, x1, y1),
            Some(b) => (b.0.min(x0), b.1.min(y0), b.2.max(x1), b.3.max(y1)),
        });
    };
    if depth <= 64
        && let Some(cell) = cell_map.get(cell_name)
    {
        for elem in &cell.elems {
            match elem {
                GdsElement::GdsBoundary(b) => {
                    for p in &b.xy {
                        grow(p.x as i64, p.y as i64, p.x as i64, p.y as i64);
                    }
                }
                GdsElement::GdsPath(p) => {
                    let w = (p.width.unwrap_or(0) as i64 + 1) / 2;
                    for q in &p.xy {
                        grow(
                            q.x as i64 - w,
                            q.y as i64 - w,
                            q.x as i64 + w,
                            q.y as i64 + w,
                        );
                    }
                }
                GdsElement::GdsBox(b) => {
                    for p in &b.xy {
                        grow(p.x as i64, p.y as i64, p.x as i64, p.y as i64);
                    }
                }
                GdsElement::GdsStructRef(sr) => {
                    if let Some(cb) = cell_bbox(&sr.name, cell_map, memo, depth + 1) {
                        let tr = Transform::from_strans(sr.strans.as_ref(), sr.xy.x, sr.xy.y);
                        let (x0, y0, x1, y1) = placed_bbox(&tr, cb);
                        grow(x0, y0, x1, y1);
                    }
                }
                GdsElement::GdsArrayRef(ar) => {
                    if let Some(cb) = cell_bbox(&ar.name, cell_map, memo, depth + 1) {
                        let (cols, rows) = (ar.cols as i32, ar.rows as i32);
                        let col_dx = (ar.xy[1].x - ar.xy[0].x) / cols;
                        let col_dy = (ar.xy[1].y - ar.xy[0].y) / cols;
                        let row_dx = (ar.xy[2].x - ar.xy[0].x) / rows;
                        let row_dy = (ar.xy[2].y - ar.xy[0].y) / rows;
                        for c in [0, cols - 1] {
                            for r in [0, rows - 1] {
                                let ix = ar.xy[0].x + c * col_dx + r * row_dx;
                                let iy = ar.xy[0].y + c * col_dy + r * row_dy;
                                let tr = Transform::from_strans(ar.strans.as_ref(), ix, iy);
                                let (x0, y0, x1, y1) = placed_bbox(&tr, cb);
                                grow(x0, y0, x1, y1);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    memo.insert(cell_name.to_string(), bb);
    bb
}

/// A box's corners through a transform, and the box round them.
fn placed_bbox(tr: &Transform, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> (i64, i64, i64, i64) {
    let mut out: Option<(i64, i64, i64, i64)> = None;
    for (x, y) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        let p = tr.apply(x as i32, y as i32);
        let (px, py) = (p.x as i64, p.y as i64);
        out = Some(match out {
            None => (px, py, px, py),
            Some(b) => (b.0.min(px), b.1.min(py), b.2.max(px), b.3.max(py)),
        });
    }
    out.expect("four corners")
}

/// What the flattener reads and records besides geometry: the layers it keeps, the
/// waivers to match instances against, the memo of cell boxes for the instances that
/// match, and the layers read inside named cells only.
struct Waiving<'a> {
    needed: Needed<'a>,
    waivers: &'a [crate::pdk::Waiver],
    boxes: HashMap<String, Option<(i64, i64, i64, i64)>>,
    scopes: &'a [crate::pdk::CellScope],
    /// Record the shapes drawn with no area, on every layer.
    zero_area: bool,
}

impl Waiving<'_> {
    /// The scopes an instance of `cell` opens, as a mask over [`Self::scopes`].
    fn opens(&self, cell: &str) -> u64 {
        self.scopes
            .iter()
            .enumerate()
            .filter(|(_, s)| s.matches_cell(cell))
            .fold(0, |m, (i, _)| m | 1 << i)
    }

    /// Insert `xy` on `(layer, datatype)`, and on every scope open in `active` that
    /// reads that layer.
    fn insert(
        &self,
        out: &mut FlatLayout,
        active: u64,
        layer: i16,
        datatype: i16,
        xy: &[GdsPoint],
    ) {
        out.insert_xy(layer, datatype, xy);
        if active == 0 {
            return;
        }
        for (i, s) in self.scopes.iter().enumerate() {
            if active & (1 << i) != 0 && s.src == (layer, datatype) {
                out.insert_xy(s.key.0, s.key.1, xy);
            }
        }
    }

    /// Record a placed instance of `cell` once for each waiver that names it.
    fn note(
        &mut self,
        cell: &str,
        cell_map: &HashMap<&str, &GdsStruct>,
        transform: &Transform,
        out: &mut FlatLayout,
    ) {
        for (i, w) in self.waivers.iter().enumerate() {
            if !w.matches_cell(cell) {
                continue;
            }
            if let Some(cb) = cell_bbox(cell, cell_map, &mut self.boxes, 0) {
                let (x0, y0, x1, y1) = placed_bbox(transform, cb);
                out.push_waived_instance(crate::layout::WaivedInstance {
                    cell: cell.to_string(),
                    waiver: i,
                    x0: x0 as i32,
                    y0: y0 as i32,
                    x1: x1 as i32,
                    y1: y1 as i32,
                });
            }
        }
    }
}

fn flatten_cell(
    cell_name: &str,
    cell_map: &HashMap<&str, &GdsStruct>,
    transform: &Transform,
    depth: u32,
    out: &mut FlatLayout,
    waiving: &mut Waiving,
    active: u64,
) {
    if depth > 64 {
        eprintln!("flatten: depth limit reached inside cell '{}'", cell_name);
        return;
    }
    let Some(cell) = cell_map.get(cell_name) else {
        eprintln!("flatten: cell '{}' not found in library", cell_name);
        return;
    };

    for elem in &cell.elems {
        if waiving.zero_area
            && let Some((layer, datatype, p)) = no_area(elem)
        {
            let p = transform.apply(p.x, p.y);
            out.push_zero_area(crate::layout::ZeroArea {
                layer,
                datatype,
                x: p.x,
                y: p.y,
            });
        }
        match elem {
            GdsElement::GdsBoundary(b) if wanted(waiving.needed, b.layer, b.datatype) => {
                let new_xy: Vec<GdsPoint> =
                    b.xy.iter().map(|p| transform.apply(p.x, p.y)).collect();
                waiving.insert(out, active, b.layer, b.datatype, &new_xy);
            }
            GdsElement::GdsPath(p) if wanted(waiving.needed, p.layer, p.datatype) => {
                if let Some(xy) = path_outline(p, transform) {
                    waiving.insert(out, active, p.layer, p.datatype, &xy);
                }
            }
            GdsElement::GdsBox(b) if wanted(waiving.needed, b.layer, b.boxtype) => {
                // A BOX is a rectangle; BOXTYPE plays the role of the datatype.
                let xy: Vec<GdsPoint> = b.xy.iter().map(|p| transform.apply(p.x, p.y)).collect();
                waiving.insert(out, active, b.layer, b.boxtype, &xy);
            }
            GdsElement::GdsStructRef(sr) => {
                let child_tr = Transform::from_strans(sr.strans.as_ref(), sr.xy.x, sr.xy.y);
                let composed = transform.compose(&child_tr);
                waiving.note(&sr.name, cell_map, &composed, out);
                let active = active | waiving.opens(&sr.name);
                flatten_cell(
                    &sr.name,
                    cell_map,
                    &composed,
                    depth + 1,
                    out,
                    waiving,
                    active,
                );
            }
            GdsElement::GdsArrayRef(ar) => {
                let cols = ar.cols as i32;
                let rows = ar.rows as i32;
                // Per GDS spec:
                //   xy[1] = origin + cols × col_step
                //   xy[2] = origin + rows × row_step
                let col_dx = (ar.xy[1].x - ar.xy[0].x) / cols;
                let col_dy = (ar.xy[1].y - ar.xy[0].y) / cols;
                let row_dx = (ar.xy[2].x - ar.xy[0].x) / rows;
                let row_dy = (ar.xy[2].y - ar.xy[0].y) / rows;
                for c in 0..cols {
                    for r in 0..rows {
                        let ix = ar.xy[0].x + c * col_dx + r * row_dx;
                        let iy = ar.xy[0].y + c * col_dy + r * row_dy;
                        let child_tr = Transform::from_strans(ar.strans.as_ref(), ix, iy);
                        let composed = transform.compose(&child_tr);
                        waiving.note(&ar.name, cell_map, &composed, out);
                        let active = active | waiving.opens(&ar.name);
                        flatten_cell(
                            &ar.name,
                            cell_map,
                            &composed,
                            depth + 1,
                            out,
                            waiving,
                            active,
                        );
                    }
                }
            }
            GdsElement::GdsTextElem(t) if wanted(waiving.needed, t.layer, t.texttype) => {
                let p = transform.apply(t.xy.x, t.xy.y);
                out.insert_text(
                    t.layer,
                    t.texttype,
                    crate::layout::Text {
                        string: t.string.clone(),
                        x: p.x,
                        y: p.y,
                    },
                );
            }
            _ => {} // node, or an element on an unwanted layer
        }
    }
}

/// A polygon, box or path drawn with no area, or a path whose points all coincide, as
/// KLayout's `zeroarea.rb` reads them: its layer, datatype and first vertex.
fn no_area(elem: &GdsElement) -> Option<(i16, i16, GdsPoint)> {
    let twice_area = |xy: &[GdsPoint]| {
        let n = xy.len();
        (0..n)
            .map(|i| {
                let (a, b) = (&xy[i], &xy[(i + 1) % n]);
                a.x as i64 * b.y as i64 - b.x as i64 * a.y as i64
            })
            .sum::<i64>()
    };
    match elem {
        GdsElement::GdsBoundary(b) if twice_area(&b.xy) == 0 => {
            Some((b.layer, b.datatype, b.xy.first()?.clone()))
        }
        GdsElement::GdsBox(b) if twice_area(&b.xy) == 0 => {
            Some((b.layer, b.boxtype, b.xy.first()?.clone()))
        }
        GdsElement::GdsPath(p)
            if p.width.unwrap_or(0) == 0 || p.xy.iter().all(|q| *q == p.xy[0]) =>
        {
            Some((p.layer, p.datatype, p.xy.first()?.clone()))
        }
        _ => None,
    }
}

/// The outline of a `GdsPath` (a centreline with a width), placed by `transform`: one
/// polygon, its ends as `path_type` says (0 = flush, 1/2 = extended by a half-width,
/// 4 = explicit `begin_extn`/`end_extn`; rounded ends, type 1, by their bounding
/// square, a superset that never under-fills).  `None` for a path that encloses no
/// area.
fn path_outline(path: &GdsPath, transform: &Transform) -> Option<Vec<GdsPoint>> {
    let width = path.width?; // zero-width path encloses no area
    if width == 0 || path.xy.len() < 2 {
        return None;
    }
    let hw = width.unsigned_abs() as f64 / 2.0;
    // Consecutive duplicate points carry no direction and would divide by zero below.
    let mut pts: Vec<(f64, f64)> = Vec::with_capacity(path.xy.len());
    for p in &path.xy {
        let q = (p.x as f64, p.y as f64);
        if pts.last() != Some(&q) {
            pts.push(q);
        }
    }
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let ptype = path.path_type.unwrap_or(0);
    let cap = |is_begin: bool| -> f64 {
        match ptype {
            1 | 2 => hw,
            4 => {
                let e = if is_begin {
                    path.begin_extn
                } else {
                    path.end_extn
                };
                e.unwrap_or(0) as f64
            }
            _ => 0.0,
        }
    };

    // One polygon for the whole path, its sides the offset polylines joined at each
    // bend where the two offset lines meet - the outline KLayout draws for it.  A
    // rectangle per segment, extended by the half width at each joint, is the same
    // shape only for right-angle bends; at a 45° bend the extension sticks out past
    // the true outline by a fifth of a micron, and its corner is a vertex the layout
    // never drew - which an off-grid check then reported, at a 1 nm database unit, on
    // the diagonal corners of every power ring.
    let dirs: Vec<(f64, f64)> = pts
        .windows(2)
        .map(|w| {
            let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
            let len = dx.hypot(dy);
            (dx / len, dy / len)
        })
        .collect();
    let side = |sign: f64| -> Vec<(f64, f64)> {
        let mut v = Vec::with_capacity(n + 2);
        let off = |i: usize, (x, y): (f64, f64)| {
            let (ux, uy) = dirs[i];
            (x - uy * hw * sign, y + ux * hw * sign)
        };
        let (u0x, u0y) = dirs[0];
        let ea = cap(true);
        v.push(off(0, (pts[0].0 - u0x * ea, pts[0].1 - u0y * ea)));
        for j in 1..n - 1 {
            let (ax, ay) = off(j - 1, pts[j]);
            let (bx, by) = off(j, pts[j]);
            let (ux, uy) = dirs[j - 1];
            let (vx, vy) = dirs[j];
            let cross = ux * vy - uy * vx;
            if cross.abs() < 1e-9 {
                // Straight on, or doubling back: no single meeting point.
                v.push((ax, ay));
                if ux * vx + uy * vy < 0.0 {
                    v.push((bx, by));
                }
                continue;
            }
            // Where the two offset lines meet: a + u*t with (a + u*t - b) x v = 0.
            let t = ((bx - ax) * vy - (by - ay) * vx) / cross;
            let (mx, my) = (ax + ux * t, ay + uy * t);
            // A very sharp bend would run the meeting point far out; bevel it instead.
            if (mx - pts[j].0).hypot(my - pts[j].1) > 4.0 * hw {
                v.push((ax, ay));
                v.push((bx, by));
            } else {
                v.push((mx, my));
            }
        }
        let (u1x, u1y) = dirs[n - 2];
        let eb = cap(false);
        v.push(off(
            n - 2,
            (pts[n - 1].0 + u1x * eb, pts[n - 1].1 + u1y * eb),
        ));
        v
    };
    let left = side(1.0);
    let mut right = side(-1.0);
    right.reverse();
    Some(
        left.iter()
            .chain(right.iter())
            .chain(std::iter::once(&left[0]))
            .map(|&(x, y)| transform.apply(x.round() as i32, y.round() as i32))
            .collect(),
    )
}

pub fn flatten_to_elems(
    topcell: &str,
    lib: &GdsLibrary,
    needed: Needed,
    waivers: &[crate::pdk::Waiver],
    scopes: &[crate::pdk::CellScope],
    zero_area: bool,
) -> FlatLayout {
    let cell_map: HashMap<&str, &GdsStruct> =
        lib.structs.iter().map(|s| (s.name.as_str(), s)).collect();

    let mut out = FlatLayout::new();
    let mut waiving = Waiving {
        needed,
        waivers,
        boxes: HashMap::new(),
        scopes,
        zero_area,
    };
    let active = waiving.opens(topcell);
    flatten_cell(
        topcell,
        &cell_map,
        &Transform::identity(),
        0,
        &mut out,
        &mut waiving,
        active,
    );
    out.shrink_to_fit();
    out
}
