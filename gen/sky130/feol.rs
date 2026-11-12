// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The front end: wells, implants, diffusion and tap, poly and licon.

use super::{Corpus, STEP, Shape, bx, ell, ring};

pub(super) fn generate(c: &Corpus<'_>) {
    for p in &PLAIN {
        plain(c, p);
    }
    dnwell(c);
    nwell(c);
    implants(c);
    difftap(c);
    thkox(c);
    poly(c);
    for l in ["nsdm", "psdm"] {
        sdm(c, l);
    }
    licon(c);
}

/// A layer with a width and a space of its own, drawn alone, or inside `within` when the
/// rule holds only there.
struct Plain {
    deck: &'static str,
    layer: &'static str,
    width: Option<(&'static str, f64)>,
    space: Option<(&'static str, f64)>,
    within: Option<&'static str>,
}

const fn p(
    deck: &'static str,
    width: Option<(&'static str, f64)>,
    space: Option<(&'static str, f64)>,
) -> Plain {
    Plain {
        deck,
        layer: deck,
        width,
        space,
        within: None,
    }
}

const PLAIN: [Plain; 15] = [
    p("dnwell", Some(("dnwell.1", 3.0)), None),
    p("nwell", Some(("nwell.1", 0.84)), Some(("nwell.2a", 1.27))),
    p("hvtp", Some(("hvtp.1", 0.38)), Some(("hvtp.2", 0.38))),
    p("pwde", Some(("pwde.1", 0.84)), None),
    p("hvtr", Some(("hvtr.1", 0.38)), None),
    p("lvtn", Some(("lvtn.1a", 0.38)), Some(("lvtn.2", 0.38))),
    p("ncm", Some(("ncm.1", 0.38)), Some(("ncm.2a", 0.38))),
    p("rpm", Some(("rpm.1a", 1.27)), Some(("rpm.2", 0.84))),
    p("urpm", Some(("urpm.1a", 1.27)), Some(("urpm.2", 0.84))),
    p("npc", Some(("npc.1", 0.27)), Some(("npc.2", 0.27))),
    p("nsm", Some(("nsm.2", 3.0)), Some(("nsm.1", 4.0))),
    p("tunm", Some(("tunm.1", 0.41)), Some(("tunm.2", 0.5))),
    p("hvi", Some(("hvi.1", 0.6)), Some(("hvi.2a", 0.7))),
    p("hvntm", Some(("hvntm.1", 0.7)), Some(("hvntm.2", 0.7))),
    Plain {
        deck: "ldntm",
        layer: "ldntm",
        width: Some(("ldntm.1", 0.7)),
        space: Some(("ldntm.2", 0.7)),
        within: Some("areaid.ce"),
    },
];

fn plain(c: &Corpus<'_>, p: &Plain) {
    let (deck, l) = (p.deck, p.layer);
    let w = p.width.map_or(1.0, |(id, v)| c.v(id, "min_width", v));
    let len = 5.0 * w.max(1.0);
    let within = |mut shapes: Vec<Shape>| {
        if let Some(m) = p.within {
            shapes.push(bx(m, -2.0, -2.0, 2.0 * len + 4.0, len + 4.0));
        }
        shapes
    };
    if let Some((id, _)) = p.width {
        c.pair(
            deck,
            id,
            "narrow",
            within(vec![bx(l, 0.0, 0.0, w, len)]),
            within(vec![bx(l, 0.0, 0.0, w - STEP, len)]),
        );
    }
    if let Some((id, v)) = p.space {
        let s = c.v(id, "min_space", v);
        c.v(id, "min_notch", v);
        let apart = |gap: f64| within(vec![bx(l, 0.0, 0.0, w, len), bx(l, w + gap, 0.0, w, len)]);
        c.pair(deck, id, "close", apart(s), apart(s - STEP));
    }
}

/// Two `w`-wide bars `gap` apart, `len` long.
fn bars(l: &'static str, w: f64, gap: f64, len: f64) -> Vec<Shape> {
    vec![bx(l, 0.0, 0.0, w, len), bx(l, w + gap, 0.0, w, len)]
}

fn dnwell(c: &Corpus<'_>) {
    let s = c.v("dnwell.2", "min_space", 6.3);
    c.v("dnwell.2", "min_notch", 6.3);
    c.pair(
        "dnwell",
        "dnwell.2",
        "close",
        bars("dnwell", 3.0, s, 15.0),
        bars("dnwell", 3.0, s - STEP, 15.0),
    );
    // Under a 20 V marker the space is not checked.
    let mut marked = bars("dnwell", 3.0, s - STEP, 15.0);
    marked.push(bx("uhvi", -1.0, -1.0, 8.0 + s, 17.0));
    c.pair(
        "dnwell",
        "dnwell.2",
        "uhvi",
        marked,
        bars("dnwell", 3.0, s - STEP, 15.0),
    );
}

fn nwell(c: &Corpus<'_>) {
    // A ring of nwell over a dnwell plate: the hole is the p-well pocket, enclosed by the
    // dnwell by 1.03 µm.
    let e = c.v("nwell.6", "min_enclosure", 1.03);
    let pocket = |e: f64| {
        let mut v = ring("nwell", -1.0, -1.0, 12.0, 1.0 + e);
        v.push(bx("dnwell", 0.0, 0.0, 10.0, 10.0));
        v
    };
    c.pair("nwell", "nwell.6", "pocket", pocket(e), pocket(e - STEP));
    // An nwell under a high-voltage marker lies wholly inside one.
    c.pair(
        "nwell",
        "nwell.9",
        "marker",
        vec![
            bx("nwell", 0.0, 0.0, 3.0, 3.0),
            bx("hvi", -0.5, -0.5, 4.0, 4.0),
        ],
        vec![
            bx("nwell", 0.0, 0.0, 3.0, 3.0),
            bx("hvi", -0.5, -0.5, 3.0, 4.0),
        ],
    );
}

fn implants(c: &Corpus<'_>) {
    // pwde's space holds under a 20 V marker only.
    let s = c.v("pwde.2", "min_space", 1.27);
    let marked = |gap: f64| {
        let mut v = bars("pwde", 0.84, gap, 5.0);
        v.push(bx("vhvi", -1.0, -1.0, 4.0 + gap, 7.0));
        v
    };
    c.pair("pwde", "pwde.2", "vhvi", marked(s), marked(s - STEP));

    let s = c.v("hvtr.2", "min_space", 0.38);
    let beside = |gap: f64| {
        vec![
            bx("hvtr", 0.0, 0.0, 0.38, 2.0),
            bx("hvtp", 0.38 + gap, 0.0, 0.38, 2.0),
        ]
    };
    c.pair("hvtr", "hvtr.2", "close", beside(s), beside(s - STEP));
    // Drawn edge to edge, the two are a space of nothing.
    c.pair("hvtr", "hvtr.2", "abut", beside(s), beside(0.0));
    c.pair(
        "hvtr",
        "hvtr.2_a",
        "overlap",
        beside(1.0),
        vec![
            bx("hvtr", 0.0, 0.0, 1.0, 2.0),
            bx("hvtp", 0.5, 0.0, 1.0, 2.0),
        ],
    );

    // lvtn lies inside or outside nwell, never across its edge.
    let well = |x: f64| {
        vec![
            bx("nwell", 0.0, 0.0, 3.0, 3.0),
            bx("lvtn", x, 1.0, 1.0, 1.0),
        ]
    };
    c.pair("lvtn", "MR_lvtn.OVL.2", "straddle", well(1.0), well(2.5));

    // Prohibited layers: any shape is one.
    for (deck, id) in [("tunm", "MR_tunm.CON.1"), ("rdl", "MR_rdl.CON.1")] {
        c.pair(
            deck,
            id,
            "present",
            vec![bx("diff", 0.0, 0.0, 1.0, 1.0)],
            vec![bx(deck, 0.0, 0.0, 12.0, 12.0)],
        );
    }
    let w = c.v("rdl.1", "min_width", 10.0);
    c.pair(
        "rdl",
        "rdl.1",
        "narrow",
        vec![bx("rdl", 0.0, 0.0, w, 50.0)],
        vec![bx("rdl", 0.0, 0.0, w - STEP, 50.0)],
    );
    let s = c.v("rdl.2", "min_space", 10.0);
    c.pair(
        "rdl",
        "rdl.2",
        "close",
        bars("rdl", 10.0, s, 50.0),
        bars("rdl", 10.0, s - STEP, 50.0),
    );
}

fn difftap(c: &Corpus<'_>) {
    // Across the core marker: a rectangle half in, half out.
    for (id, l) in [("difftap.1", "diff"), ("difftap.1_b", "tap")] {
        let w = c.v(id, "min_width", 0.15);
        let across = |w: f64| vec![bx("areaid.ce", 0.0, 0.0, 2.0, 2.0), bx(l, 1.0, 0.5, 2.0, w)];
        c.pair("difftap", id, "across", across(w), across(w - STEP));
        // Inside, ending on the marker's edge, which KLayout reads as outside it.
        let ends = |w: f64| vec![bx("areaid.ce", 0.0, 0.0, 2.0, 2.0), bx(l, 0.5, 0.5, 1.5, w)];
        c.pair("difftap", id, "edge", ends(w), ends(w - STEP));
    }
    for (id, l, v) in [("difftap.1_a", "diff", 0.15), ("difftap.1_c", "tap", 0.15)] {
        let w = c.v(id, "min_width", v);
        c.pair(
            "difftap",
            id,
            "narrow",
            vec![bx(l, 0.0, 0.0, w, 1.0)],
            vec![bx(l, 0.0, 0.0, w - STEP, 1.0)],
        );
    }
    let w = c.v("difftap.2", "min_width", 0.14);
    let core = |w: f64| {
        vec![
            bx("areaid.ce", -1.0, -1.0, 3.0, 3.0),
            bx("diff", 0.0, 0.0, w, 1.0),
        ]
    };
    c.pair("difftap", "difftap.2", "core", core(w), core(w - STEP));
    let s = c.v("difftap.3", "min_space", 0.27);
    let beside = |gap: f64| {
        vec![
            bx("diff", 0.0, 0.0, 0.5, 1.0),
            bx("tap", 0.5 + gap, 0.0, 0.5, 1.0),
        ]
    };
    c.pair("difftap", "difftap.3", "close", beside(s), beside(s - STEP));
}

fn thkox(c: &Corpus<'_>) {
    let w = c.v("thkox.1", "min_width", 0.6);
    c.pair(
        "thkox",
        "thkox.1",
        "narrow",
        vec![bx("thkox", 0.0, 0.0, w, 3.0)],
        vec![bx("thkox", 0.0, 0.0, w - STEP, 3.0)],
    );
    let s = c.v("thkox.2", "min_space", 0.7);
    c.pair(
        "thkox",
        "thkox.2",
        "close",
        bars("thkox", 0.6, s, 3.0),
        bars("thkox", 0.6, s - STEP, 3.0),
    );
    let on = |x: f64| {
        vec![
            bx("diff", 0.0, 0.0, 3.0, 3.0),
            bx("thkox", x, 1.0, 1.0, 1.0),
        ]
    };
    c.pair("thkox", "MR_thkox.CON.1", "straddle", on(1.0), on(2.5));
}

fn poly(c: &Corpus<'_>) {
    let w = c.v("poly.1a", "min_width", 0.15);
    c.pair(
        "poly",
        "poly.1a",
        "narrow",
        vec![bx("poly", 0.0, 0.0, w, 1.0)],
        vec![bx("poly", 0.0, 0.0, w - STEP, 1.0)],
    );
    let s = c.v("poly.2", "min_space", 0.21);
    c.pair(
        "poly",
        "poly.2",
        "close",
        bars("poly", w, s, 1.0),
        bars("poly", w, s - STEP, 1.0),
    );
    // In the core, minimum-width lines run closer.
    let s = c.v("poly.3", "min_space", 0.16);
    let core = |gap: f64| {
        let mut v = bars("poly", w, gap, 1.0);
        v.push(bx("areaid.ce", -1.0, -1.0, 3.0, 3.0));
        v
    };
    c.pair("poly", "poly.3", "core", core(s), core(s - STEP));
}

/// nsdm and psdm: the periphery, the core, and across the core marker's edge.
fn sdm(c: &Corpus<'_>, l: &'static str) {
    let id = |n: &str| format!("{l}.{n}");
    let ce = || bx("areaid.ce", 0.0, 0.0, 3.0, 3.0);

    let s = c.v(&id("1"), "min_space", 0.38);
    c.pair(
        l,
        &id("1"),
        "close",
        bars(l, 0.38, s, 2.0),
        bars(l, 0.38, s - STEP, 2.0),
    );
    let w = c.v(&id("2"), "min_width", 0.38);
    c.pair(
        l,
        &id("2"),
        "narrow",
        vec![bx(l, 0.0, 0.0, w, 2.0)],
        vec![bx(l, 0.0, 0.0, w - STEP, 2.0)],
    );
    // A bar across the marker's edge.
    let across = |w: f64| vec![ce(), bx(l, 2.0, 1.0, 2.0, w)];
    c.pair(l, &id("3"), "across", across(w), across(w - STEP));
    // KLayout reads the marker's own edge as outside it: a bar inside that ends on the
    // edge is across it.
    let ends = |w: f64| vec![ce(), bx(l, 1.0, 1.0, 2.0, w)];
    c.pair(l, &id("3"), "edge", ends(w), ends(w - STEP));
    // A gap across the marker's edge: one shape inside, one outside.
    let s = c.v(&id("4"), "min_space", 0.38);
    let gap = |gap: f64| {
        vec![
            ce(),
            bx(l, 1.0, 1.0, 1.8, 1.0),
            bx(l, 2.8 + gap, 1.0, 1.0, 1.0),
        ]
    };
    c.pair(l, &id("4"), "across", gap(s), gap(s - STEP));
    // A notch across the edge: one shape, its slot half in, half out.
    let slot = |s: f64| {
        let (a, b) = (2.85, 2.85 + s);
        vec![
            ce(),
            Shape::Poly(
                l,
                vec![
                    (1.0, 1.0),
                    (4.0, 1.0),
                    (4.0, 2.5),
                    (b, 2.5),
                    (b, 1.5),
                    (a, 1.5),
                    (a, 2.5),
                    (1.0, 2.5),
                ],
            ),
        ]
    };
    c.pair(l, &id("4"), "notch", slot(s), slot(s - STEP));

    let core = |mut v: Vec<Shape>| {
        v.push(bx("areaid.ce", -1.0, -1.0, 5.0, 5.0));
        v
    };
    let w = c.v(&id("5"), "min_width", 0.29);
    c.pair(
        l,
        &id("5"),
        "core",
        core(vec![bx(l, 0.0, 0.0, w, 2.0)]),
        core(vec![bx(l, 0.0, 0.0, w - STEP, 2.0)]),
    );
    // Corner to corner: no parallel run, so only the euclidian space applies.
    let s = c.v(&id("6"), "min_space", 0.29);
    c.v(&id("6"), "min_notch", 0.29);
    let mut d = (s / 2.0_f64.sqrt() / STEP).ceil() * STEP;
    if (d - STEP) * 2.0_f64.sqrt() >= s {
        d -= STEP;
    }
    let corner = |d: f64| {
        core(vec![
            bx(l, 0.0, 0.0, 1.0, 1.0),
            bx(l, 1.0 + d, 1.0 + d, 1.0, 1.0),
        ])
    };
    c.pair(l, &id("6"), "corner", corner(d), corner(d - STEP));
    let s = c.v(&id("6a"), "min_space", 0.38);
    c.pair(
        l,
        &id("6a"),
        "core",
        core(bars(l, 0.38, s, 2.0)),
        core(bars(l, 0.38, s - STEP, 2.0)),
    );

    if l == "psdm" {
        let implants = |overlap: f64| {
            vec![
                bx("diff", 0.0, 0.0, 2.0, 1.0),
                bx("nsdm", -0.5, -0.5, 1.5 + overlap, 2.0),
                bx("psdm", 1.0, -0.5, 1.5, 2.0),
            ]
        };
        c.pair(
            "psdm",
            "nsdm_psdm_overlap",
            "diff",
            implants(0.0),
            implants(0.1),
        );
    }
}

fn licon(c: &Corpus<'_>) {
    let w = c.v("licon.1", "exact_edge_length", 0.17);
    c.pair(
        "licon",
        "licon.1",
        "size",
        vec![bx("licon1", 0.0, 0.0, w, w)],
        vec![bx("licon1", 0.0, 0.0, w, w + STEP)],
    );
    c.pair(
        "licon",
        "licon.1_c",
        "ell",
        vec![bx("licon1", 0.0, 0.0, w, w)],
        vec![ell("licon1", 0.0, 0.0, w, 0.5)],
    );
    let s = c.v("MR_licon.SP.1", "min_space", 0.17);
    c.pair(
        "licon",
        "MR_licon.SP.1",
        "close",
        bars("licon1", w, s, w),
        bars("licon1", w, s - STEP, w),
    );

    // A licon on diffusion keeps away from npc.
    let s = c.v("licon.13", "min_space", 0.09);
    let npc = |gap: f64| {
        vec![
            bx("diff", 0.0, 0.0, 1.0, 1.0),
            bx("licon1", 0.4, 0.4, w, w),
            bx("npc", 0.4 + w + gap, 0.0, 0.5, 1.0),
        ]
    };
    c.pair("licon", "licon.13", "close", npc(s), npc(s - STEP));
    c.pair("licon", "licon.13", "abut", npc(s), npc(0.0));
    c.pair(
        "licon",
        "licon.13_a",
        "overlap",
        npc(0.5),
        vec![
            bx("diff", 0.0, 0.0, 1.0, 1.0),
            bx("licon1", 0.4, 0.4, w, w),
            bx("npc", 0.0, 0.0, 1.0, 1.0),
        ],
    );
    // Not on poly and diffusion at once.
    let gate = |x: f64| {
        vec![
            bx("diff", 0.0, 0.0, 2.0, 1.0),
            bx("poly", 0.9, -0.5, 0.15, 2.0),
            bx("licon1", x, 0.4, w, w),
        ]
    };
    c.pair("licon", "licon.17", "gate", gate(0.4), gate(0.95));

    // A poly licon in the core, enclosed by npc.
    let e = c.v("licon.6", "min_enclosure", 0.045);
    let core = |npc: Option<f64>| {
        let mut v = vec![
            bx("areaid.ce", -1.0, -1.0, 3.0, 3.0),
            bx("poly", 0.0, 0.0, 0.5, 0.5),
            bx("licon1", 0.15, 0.15, w, w),
        ];
        if let Some(e) = npc {
            v.push(bx("npc", 0.15 - e, 0.15 - 0.3, w + 2.0 * e, w + 0.6));
        }
        v
    };
    c.pair(
        "licon",
        "licon.6",
        "short",
        core(Some(e)),
        core(Some(e - STEP)),
    );
    c.pair("licon", "licon.6", "uncovered", core(Some(e)), core(None));
}
