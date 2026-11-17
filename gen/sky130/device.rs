// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Magic's device rules, on the device types the layout reads as: each pattern draws
//! the drawn layers that make the type (diffusion or tap, its implant, the well, the
//! high-voltage marker), the implants flush with the diffusion they type.

use super::{Corpus, STEP, Shape, bx};

pub(super) fn generate(c: &Corpus<'_>) {
    devdiff(c);
}

/// A `w`×`h` diffusion or tap at (x, y) under `marks`, each drawn over it exactly.
fn typed(l: &'static str, marks: &[&'static str], x: f64, y: f64, w: f64, h: f64) -> Vec<Shape> {
    let mut v = vec![bx(l, x, y, w, h)];
    v.extend(marks.iter().map(|m| bx(m, x, y, w, h)));
    v
}

const NDIFF: (&str, &[&str]) = ("diff", &["nsdm"]);
const PDIFF: (&str, &[&str]) = ("diff", &["psdm"]);
const NTAP: (&str, &[&str]) = ("tap", &["nsdm"]);
const PTAP: (&str, &[&str]) = ("tap", &["psdm"]);
const MVNDIFF: (&str, &[&str]) = ("diff", &["nsdm", "hvi"]);
const MVPDIFF: (&str, &[&str]) = ("diff", &["psdm", "hvi"]);
const MVNTAP: (&str, &[&str]) = ("tap", &["nsdm", "hvi"]);
const MVPTAP: (&str, &[&str]) = ("tap", &["psdm", "hvi"]);

fn at(t: (&'static str, &[&'static str]), x: f64, y: f64, w: f64, h: f64) -> Vec<Shape> {
    typed(t.0, t.1, x, y, w, h)
}

/// One 1 µm square of `a` and one of `b` to its right, `gap` apart, each in its own
/// n-well grown by `wa` / `wb` when given.
fn beside(
    a: (&'static str, &[&'static str]),
    wa: Option<f64>,
    b: (&'static str, &[&'static str]),
    wb: Option<f64>,
    gap: f64,
) -> Vec<Shape> {
    let mut v = at(a, 0.0, 0.0, 1.0, 1.0);
    v.extend(at(b, 1.0 + gap, 0.0, 1.0, 1.0));
    if let Some(e) = wa {
        v.push(bx("nwell", -e, -e, 1.0 + 2.0 * e, 1.0 + 2.0 * e));
    }
    if let Some(e) = wb {
        v.push(bx("nwell", 1.0 + gap - e, -e, 1.0 + 2.0 * e, 1.0 + 2.0 * e));
    }
    v
}

/// `t` in an n-well `e` past it on the left and 1 µm past it elsewhere.
fn in_well(t: (&'static str, &[&'static str]), e: f64) -> Vec<Shape> {
    let mut v = at(t, 0.0, 0.0, 1.0, 1.0);
    v.push(bx("nwell", -e, -1.0, 2.0 + e, 3.0));
    v
}

/// `t` `gap` left of an n-well `w` µm square.
fn off_well(t: (&'static str, &[&'static str]), gap: f64) -> Vec<Shape> {
    let mut v = at(t, 0.0, 0.0, 1.0, 1.0);
    v.push(bx("nwell", 1.0 + gap, -0.5, 2.0, 2.0));
    v
}

/// A transistor across a 1 µm diffusion: `implant` on the gate and `d` past it, the
/// other implant from there on.
fn fet_beside(implant: &'static str, other: &'static str, well: bool, d: f64) -> Vec<Shape> {
    let mut v = vec![
        bx("diff", 0.0, 0.0, 3.0, 1.0),
        bx("poly", 1.0, -0.2, 0.15, 1.4),
        bx(implant, 0.0, 0.0, 1.15 + d, 1.0),
        bx(other, 1.15 + d, 0.0, 1.85 - d, 1.0),
    ];
    if well {
        v.push(bx("nwell", -1.0, -1.0, 5.0, 3.0));
    }
    v
}

fn devdiff(c: &Corpus<'_>) {
    let d = "devdiff";
    let s = c.v("difftap.3", "min_space", 0.27);
    let lvmv = |g| beside(PTAP, None, MVNDIFF, None, g);
    c.pair(d, "difftap.3", "lvmv", lvmv(s), lvmv(s - STEP));
    let nfet = |g| fet_beside("nsdm", "psdm", false, g);
    c.pair(d, "difftap.3", "nfet", nfet(s), nfet(s - STEP));
    let pfet = |g| fet_beside("psdm", "nsdm", true, g);
    c.pair(d, "difftap.3", "pfet", pfet(s), pfet(s - STEP));

    for (id, t, v) in [
        ("difftap.8", PDIFF, 0.18),
        ("difftap.10", NTAP, 0.18),
        ("difftap.17", MVPDIFF, 0.33),
        ("difftap.19", MVNTAP, 0.33),
    ] {
        let e = c.v(id, "min_enclosure", v);
        c.pair(d, id, "well", in_well(t, e), in_well(t, e - STEP));
    }
    for (id, t, v) in [
        ("difftap.9", NDIFF, 0.34),
        ("difftap.11", PTAP, 0.13),
        ("difftap.24", MVNDIFF, 0.43),
    ] {
        let g = c.v(id, "min_space", v);
        c.pair(d, id, "well", off_well(t, g), off_well(t, g - STEP));
    }
    // A p-tap is outside every well: the one 0.13 off it, then one inside.
    c.v("difftap.11", "forbidden", 0.0);
    let mut inside = at(PTAP, 0.0, 0.0, 1.0, 1.0);
    inside.push(bx("nwell", -1.0, -1.0, 3.0, 3.0));
    c.pair(d, "difftap.11", "inside", off_well(PTAP, 0.13), inside);

    let w = c.v("difftap.14", "min_width", 0.29);
    c.pair(
        d,
        "difftap.14",
        "narrow",
        at(MVNDIFF, 0.0, 0.0, w, 1.0),
        at(MVNDIFF, 0.0, 0.0, w - STEP, 1.0),
    );
    let g = c.v("difftap.15a", "min_space", 0.3);
    let two = |g| beside(MVNDIFF, None, MVNDIFF, None, g);
    c.pair(d, "difftap.15a", "close", two(g), two(g - STEP));
    let g = c.v("difftap.15b", "min_space", 0.37);
    let tap = |g| beside(MVNDIFF, None, MVPTAP, None, g);
    c.pair(d, "difftap.15b", "close", tap(g), tap(g - STEP));

    // The MV p-diffusion's well, and LV n-diffusion beside it.
    let g = c.v("difftap.18", "min_space", 0.43);
    let near = |g| {
        let mut v = in_well(MVPDIFF, 0.33);
        v.extend(at(NDIFF, -0.33 - g - 1.0, 0.0, 1.0, 1.0));
        v
    };
    c.pair(d, "difftap.18", "lvndiff", near(g), near(g - STEP));
    // An LV n-tap in a well of its own, then in the MV one (difftap.21 too).
    c.v("difftap.18", "forbidden", 0.0);
    let tap = |inside: bool| {
        let mut v = in_well(MVPDIFF, 0.33);
        if inside {
            v.extend(at(NTAP, 0.5, 1.3, 0.5, 0.5));
        } else {
            v.extend(at(NTAP, 8.0, 0.0, 0.5, 0.5));
            v.push(bx("nwell", 7.0, -1.0, 2.5, 2.5));
        }
        v
    };
    c.pair(d, "difftap.18", "inside", tap(false), tap(true));
    // An MV p-tap inside the MV well, so that the space to the diffusion is short on its
    // own (the p-tap in a well is difftap.11 and .18 as well).
    let g = c.v("difftap.20", "min_space", 0.76);
    let inside = |g| {
        let mut v = at(MVPDIFF, 0.0, 0.0, 1.0, 1.0);
        v.extend(at(MVPTAP, 1.0 + g, 0.0, 1.0, 1.0));
        v.push(bx("nwell", -1.0, -1.0, 4.0 + g, 3.0));
        v
    };
    c.pair(d, "difftap.20", "inside", inside(g), inside(g - STEP));
    // LV p-diffusion in its own well, then in the MV one.
    let lv_in = |own: bool| {
        let mut v = at(MVPDIFF, 0.0, 0.0, 1.0, 1.0);
        v.push(bx("nwell", -1.0, -1.0, 3.0, 3.0));
        let x = if own { 6.0 } else { 0.0 };
        v.extend(at(PDIFF, x, 1.0 + 1.0, 1.0, 1.0));
        v.push(bx("nwell", x - 1.0, 1.0, 3.0, 3.0));
        v
    };
    c.v("difftap.21", "forbidden", 0.0);
    c.pair(d, "difftap.21", "lvpdiff", lv_in(true), lv_in(false));

    let g = c.v("difftap.22", "min_space", 0.36);
    let n = |g| beside(NDIFF, None, MVNDIFF, None, g);
    c.pair(d, "difftap.22", "n", n(g), n(g - STEP));
    let p = |g| {
        let mut v = beside(PDIFF, None, MVPDIFF, None, g);
        v.push(bx("nwell", -1.0, -1.0, 4.0 + g, 3.0));
        v
    };
    c.pair(d, "difftap.22", "p", p(g), p(g - STEP));

    for (id, t) in [("nsdm.10b", NTAP), ("psdm.10b", PTAP)] {
        let a = c.v(id, "min_area", 0.07011);
        // 0.15 wide, as long as the area needs on the grid, and a step shorter.
        let len = (a / 0.15 / STEP).ceil() * STEP;
        let tap = |len: f64| {
            let mut v = at(t, 0.0, 0.0, 0.15, len);
            if t.1 == ["nsdm"] {
                v.push(bx("nwell", -1.0, -1.0, 2.15, len + 2.0));
            }
            v
        };
        c.pair(d, id, "small", tap(len), tap(len - STEP));
    }
}
