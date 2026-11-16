// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The manufacturing grid and corner angles: `x.1b`, `x.2`, `x.2c`, `x.3a`.
//!
//! The shapes start at (5, 5) and are 4 µm across, over the tile line at 7.

use super::{Corpus, Poly, Rect, STEP};

/// KLayout's name for each layer, ours, and the sharpest corner the layer may turn
/// (`None`: diff and tap, whose bound depends on the 20 V marker; `0`: grid only).
const LAYERS: &[(&str, &str, Option<u32>)] = &[
    ("dnwell", "dnwell", Some(45)),
    ("nwell", "nwell", Some(45)),
    ("pwbm", "pwbm", Some(45)),
    ("pwde", "pwde", Some(45)),
    ("hvtp", "hvtp", Some(45)),
    ("hvtr", "hvtr", Some(45)),
    ("lvtn", "lvtn", Some(45)),
    ("ncm", "ncm", Some(45)),
    ("diff", "diff", None),
    ("tap", "tap", None),
    ("tunm", "tunm", Some(45)),
    ("poly", "poly", Some(90)),
    ("rpm", "rpm", Some(45)),
    ("npc", "npc", Some(45)),
    ("nsdm", "nsdm", Some(45)),
    ("psdm", "psdm", Some(45)),
    ("licon", "licon1", Some(90)),
    ("li", "li1", Some(45)),
    ("ct", "mcon", Some(90)),
    ("vpp", "vpp", Some(45)),
    ("m1", "met1", Some(45)),
    ("via", "via", Some(90)),
    ("m2", "met2", Some(45)),
    ("via2", "via2", Some(90)),
    ("m3", "met3", Some(45)),
    ("via3", "via3", Some(90)),
    ("nsm", "nsm", Some(45)),
    ("m4", "met4", Some(45)),
    ("via4", "via4", Some(90)),
    ("m5", "met5", Some(45)),
    ("pad", "pad", Some(45)),
    ("mf", "mf", Some(90)),
    ("hvi", "hvi", Some(45)),
    ("hvntm", "hvntm", Some(45)),
    ("vhvi", "vhvi", Some(45)),
    ("uhvi", "uhvi", Some(45)),
    ("pwell_rs", "pwell.res", Some(45)),
    ("areaid_re", "areaid.re", Some(0)),
];

const X: f64 = 5.0;
const S: f64 = 4.0;

pub(super) fn generate(c: &Corpus) {
    for &(k, l, sharpest) in LAYERS {
        grid(c, k, l);
        match sharpest {
            Some(0) => {}
            Some(a) => angle(c, k, l, l, a, "corner", &[]),
            None => {
                // Off the 20 V marker a right angle, on it 45°.
                let (off, on) = match l {
                    "diff" => ("diffOffEnUhvi", "diffEnUhvi"),
                    _ => ("tapOffEnUhvi", "tapEnUhvi"),
                };
                angle(c, k, l, off, 90, "corner", &[]);
                angle(c, k, l, on, 45, "hv", &["areaid.en", "uhvi"]);
            }
        }
    }
}

/// A square on the grid, and one with its right wall a nanometre off it: two vertices.
fn grid(c: &Corpus, k: &str, l: &'static str) {
    let id = format!("{k}_OFFGRID");
    let g = c.v(&id, "offgrid", STEP);
    c.pair(
        "offgrid",
        &id,
        "vertex",
        vec![Rect(l, [X, X, X + S, X + S])],
        vec![Rect(l, [X, X, X + S + g / 5.0, X + S])],
    );
}

/// A corner exactly `a`° and one a grid step sharper, drawn on `l` and checked on the
/// deck's `checked` layer, inside `markers`.  At 45° a right triangle with a notch cut
/// into its hypotenuse, whose tip is a reflex corner and never flagged, and one whose
/// upright is a step short; at 90° a rectangle and an octagon, and a quadrilateral
/// whose top-right corner leans a step inward.
fn angle(
    c: &Corpus,
    k: &str,
    l: &'static str,
    checked: &str,
    a: u32,
    case: &str,
    markers: &[&'static str],
) {
    let id = format!("{k}_angle");
    let min = 180.0 - a as f64 + 0.0001;
    let entry = c
        .rules
        .iter()
        .find(|r| r.id == id && r.layers[0].name == checked)
        .unwrap_or_else(|| panic!("{id} has no no_corner entry on {checked}"));
    assert_eq!(entry.check, "no_corner", "{id} on {checked}");
    assert_eq!(entry.num("min"), Some(min), "{id} on {checked}: the bound");
    let (good, bad) = if a == 45 {
        (
            vec![Poly(
                l,
                vec![
                    (X, X),
                    (X + S, X),
                    (X + S, X + S),
                    (X + S - 0.5, X + S - 0.5),
                    (X + S - 1.0, X + 0.5),
                    (X + S - 1.5, X + S - 1.5),
                ],
            )],
            vec![Poly(l, vec![(X, X), (X + S, X), (X + S, X + S - STEP)])],
        )
    } else {
        (
            vec![
                Rect(l, [X, X, X + 1.5, X + S]),
                Poly(
                    l,
                    vec![
                        (X + 2.5, X),
                        (X + 3.5, X),
                        (X + 4.0, X + 0.5),
                        (X + 4.0, X + 3.5),
                        (X + 3.5, X + S),
                        (X + 2.5, X + S),
                        (X + 2.0, X + 3.5),
                        (X + 2.0, X + 0.5),
                    ],
                ),
            ],
            vec![Poly(
                l,
                vec![(X, X), (X + S, X), (X + S - STEP, X + S), (X, X + S)],
            )],
        )
    };
    let around = || {
        markers
            .iter()
            .map(|&m| Rect(m, [X - 1.0, X - 1.0, X + S + 1.0, X + S + 1.0]))
    };
    c.pair(
        "offgrid",
        &id,
        case,
        good.into_iter().chain(around()).collect(),
        bad.into_iter().chain(around()).collect(),
    );
}
