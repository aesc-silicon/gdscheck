// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The antenna rules: one nFET whose gate is tied up a stack of every layer to met5,
//! each layer a bar along x from the stack, the one a pattern is about long enough to
//! put its ratio at the limit (good) or a grid step past it (bad), with and without a
//! p-tap under the li bar as the diode.

use super::{Corpus, Rect, STEP, Shape, bx};

/// The gate: 5 µm wide, 0.15 µm long, 0.75 µm².
const W: f64 = 5.0;
const GATE: f64 = W * 0.15;
/// The centre of the stack, over the poly pad above the gate.
const CX: f64 = 0.5;
const CY: f64 = W + 1.0;

/// Each conductor of the stack: its layer, its bar's height (its pad is a square of
/// it), and the antenna rule on it with its sidewall thickness, if it is read so.
struct Bar {
    layer: &'static str,
    h: f64,
    rule: &'static str,
    side: Option<f64>,
}

const BARS: [Bar; 6] = [
    Bar {
        layer: "li1",
        h: 0.34,
        rule: "ant.li.1",
        side: Some(0.1),
    },
    Bar {
        layer: "met1",
        h: 0.4,
        rule: "ant.met1.1",
        side: Some(0.36),
    },
    Bar {
        layer: "met2",
        h: 0.4,
        rule: "ant.met2.1",
        side: Some(0.36),
    },
    Bar {
        layer: "met3",
        h: 0.6,
        rule: "ant.met3.1",
        side: Some(0.845),
    },
    Bar {
        layer: "met4",
        h: 1.2,
        rule: "ant.met4.1",
        side: Some(0.845),
    },
    Bar {
        layer: "met5",
        h: 1.6,
        rule: "ant.met5.1",
        side: Some(1.26),
    },
];

/// The cuts of the stack: layer, size, and the antenna rule on it.
const CUTS: [(&str, f64, &str); 6] = [
    ("licon1", 0.17, "ant.licon.1"),
    ("mcon", 0.17, "ant.mcon.1"),
    ("via", 0.15, "ant.via.1"),
    ("via2", 0.2, "ant.via2.1"),
    ("via3", 0.2, "ant.via3.1"),
    ("via4", 0.8, "ant.via4.1"),
];

/// The tap the diode patterns put under the li bar, 2 µm right of the stack.
const TAP: (f64, f64) = (2.0, 0.5);
const TAP_X: f64 = 2.5;

/// The transistor, its poly up to a 0.5 µm pad round the stack, poly bar `poly` long to
/// the right of it, every conductor a bar from the stack (`len` of it, by layer), each
/// cut `n` times (by layer) in a row along its bars, and the tap if `diode`.
fn stack(
    len: &dyn Fn(&str) -> f64,
    n: &dyn Fn(&str) -> usize,
    poly: f64,
    diode: bool,
) -> Vec<Shape> {
    let mut v = vec![
        bx("diff", 0.0, 0.0, 1.0, W),
        bx("nsdm", -0.2, -0.2, 1.4, W + 0.4),
        bx("poly", 0.425, -0.13, 0.15, CY + 0.13),
        Rect("poly", [CX - 0.25, CY - 0.25, CX + 0.25 + poly, CY + 0.25]),
        Rect("npc", [CX - 0.35, CY - 0.35, CX + 0.35, CY + 0.35]),
    ];
    for b in &BARS {
        let h = b.h;
        v.push(Rect(
            b.layer,
            [
                CX - h / 2.0,
                CY - h / 2.0,
                CX - h / 2.0 + len(b.layer),
                CY + h / 2.0,
            ],
        ));
    }
    // Cuts in a row along the bars, from the stack's centre.
    for (layer, s, _) in CUTS {
        for k in 0..n(layer) {
            let x = CX + k as f64 * pitch(s);
            v.push(Rect(
                layer,
                [x - s / 2.0, CY - s / 2.0, x + s / 2.0, CY + s / 2.0],
            ));
        }
    }
    if diode {
        let (tw, th) = TAP;
        v.push(Rect(
            "tap",
            [TAP_X, CY - th / 2.0, TAP_X + tw, CY + th / 2.0],
        ));
        v.push(Rect(
            "psdm",
            [
                TAP_X - 0.2,
                CY - th / 2.0 - 0.2,
                TAP_X + tw + 0.2,
                CY + th / 2.0 + 0.2,
            ],
        ));
        v.push(Rect(
            "licon1",
            [TAP_X + 0.1, CY - 0.085, TAP_X + 0.27, CY + 0.085],
        ));
    }
    v
}

/// A bar not under test: a square pad on the stack, or for li in a diode pattern long
/// enough to reach over the tap.
fn base(layer: &str, diode: bool) -> f64 {
    let b = BARS.iter().find(|b| b.layer == layer).unwrap();
    if diode && layer == "li1" {
        TAP_X + TAP.0
    } else {
        b.h
    }
}

/// The step between cuts in a row: 0.4 µm apart.
fn pitch(s: f64) -> f64 {
    s + 0.4
}

/// `v` down to the 5 nm grid: a length at the limit, drawn.
fn grid(v: f64) -> f64 {
    (v / STEP + 1e-9).floor() * STEP
}

pub fn generate(c: &Corpus<'_>) {
    let d = "antenna";
    let diode_area = TAP.0 * TAP.1;
    for b in &BARS {
        let t = b.side.unwrap();
        let value = c.v(
            b.rule,
            "antenna_ratio",
            if b.layer == "li1" { 75.0 } else { 400.0 },
        );
        let bonus = if b.layer == "li1" { 0.0 } else { 2200.0 };
        let slope = if b.layer == "li1" { 450.0 } else { 400.0 };
        for (case, diode) in [("plain", false), ("diode", true)] {
            let limit = if diode {
                value + bonus + slope * diode_area
            } else {
                value
            };
            // The bar's perimeter at the limit: 2 (len + h) * t = limit * gate.
            let at = grid(limit * GATE / t / 2.0 - b.h);
            let make = |l: f64| {
                let len = |layer: &str| {
                    if layer == b.layer {
                        l
                    } else {
                        base(layer, diode)
                    }
                };
                stack(&len, &|_| 1, 0.0, diode)
            };
            c.pair(d, b.rule, case, make(at), make(at + STEP));
        }
    }
    // Poly over field: the pad and the gate's stems, 4.06 µm round, and a bar of the
    // pad's height adding twice its length.
    let value = c.v("ant.poly.1", "antenna_ratio", 50.0);
    let at = grid((value * GATE / 0.18 - 4.06) / 2.0);
    let make = |l: f64| stack(&|layer| base(layer, false), &|_| 1, l, false);
    c.pair(d, "ant.poly.1", "plain", make(at), make(at + STEP));
    // The cuts: as many as reach the limit, and one more.  A row of them needs its bars
    // as long; licon needs poly under its row.
    for (layer, s, rule) in CUTS {
        let (value, slope) = match rule {
            "ant.licon.1" => (3.0, None),
            "ant.mcon.1" | "ant.via.1" => (3.0, Some(18.0)),
            _ => (6.0, Some(36.0)),
        };
        let value = c.v(rule, "antenna_ratio", value);
        let cases: &[(&str, bool)] = if slope.is_some() {
            &[("plain", false), ("diode", true)]
        } else {
            &[("plain", false)]
        };
        for &(case, diode) in cases {
            let limit = if diode {
                value + slope.unwrap() * diode_area
            } else {
                value
            };
            let k = (limit * GATE / (s * s) + 1e-9).floor() as usize;
            let run = pitch(s) * k as f64 + 1.0;
            let make = |k: usize| {
                let len = |l: &str| base(l, diode).max(run);
                let poly = if layer == "licon1" { run } else { 0.0 };
                stack(&len, &|l| if l == layer { k } else { 1 }, poly, diode)
            };
            c.pair(d, rule, case, make(k), make(k + 1));
        }
    }
}
