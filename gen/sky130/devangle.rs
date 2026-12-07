// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Magic's angle rules, `x.2` and `x.3a`: a 4 µm shape at (5, 5), over the tile line
//! at 7, with one corner cut at 45° or at a slope of one in two (26.6°), one edge off.

use super::{Corpus, Poly, Rect, Shape};

const X: f64 = 5.0;
const S: f64 = 4.0;

/// The square, its top right corner cut by `dx` across and `dy` down.
fn cut(layer: &'static str, dx: f64, dy: f64) -> Vec<Shape> {
    vec![Poly(
        layer,
        vec![
            (X, X),
            (X + S, X),
            (X + S, X + S - dy),
            (X + S - dx, X + S),
            (X, X + S),
        ],
    )]
}

fn square(layer: &'static str) -> Vec<Shape> {
    vec![Rect(layer, [X, X, X + S, X + S])]
}

pub fn generate(c: &Corpus<'_>) {
    let d = "devangle";
    // 0 and 90 only: a square is clean, a 45° cut is one edge off.
    for (case, layer) in [
        ("diff", "diff"),
        ("poly", "poly"),
        ("polyfill", "poly.fill28"),
        ("li", "li1"),
    ] {
        c.pair(d, "x.2", case, square(layer), cut(layer, 1.0, 1.0));
    }
    // A tap with no implant is no type to magic.
    let ptap = |mut v: Vec<Shape>| {
        v.push(Rect("psdm", [X - 0.2, X - 0.2, X + S + 0.2, X + S + 0.2]));
        v
    };
    c.pair(
        d,
        "x.2",
        "tap",
        ptap(square("tap")),
        ptap(cut("tap", 1.0, 1.0)),
    );
    // Multiples of 45: a 45° cut is clean, a slope of one in two is one edge off.  Li
    // takes them in the SRAM core.
    let core = |mut v: Vec<Shape>| {
        v.push(Rect(
            "areaid.ce",
            [X - 1.0, X - 1.0, X + S + 1.0, X + S + 1.0],
        ));
        v
    };
    c.pair(
        d,
        "x.2",
        "licore",
        core(cut("li1", 1.0, 1.0)),
        core(cut("li1", 2.0, 1.0)),
    );
    for layer in ["met1", "met2", "met3", "met4", "met5"] {
        c.pair(d, "x.3a", layer, cut(layer, 1.0, 1.0), cut(layer, 2.0, 1.0));
    }
}
