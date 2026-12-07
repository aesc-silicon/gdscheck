// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Local interconnect to met5: the metals, the contacts and vias, the MIM capacitors,
//! the pad, density and floating metal.

use super::{Corpus, Rect, STEP, Shape, bx, ell, ring};

pub(super) fn generate(c: &Corpus<'_>) {
    li1(c);
    for k in &CUTS {
        cut(c, k);
    }
    for m in &METALS {
        metal(c, m);
    }
    for v in &VIAS {
        via(c, v);
    }
    capm(c);
    cap2m(c);
    pad(c);
    density(c);
    legacy_mcon(c);
    zero_area(c);
    floating(c);
}

/// A metal's own rules: width, space, the space beside a metal wider than 3 µm, area,
/// and the area of a hole.
struct Metal {
    deck: &'static str,
    layer: &'static str,
    width: (&'static str, f64),
    space: (&'static str, f64),
    wide: Option<(&'static str, f64)>,
    /// The area, and a rectangle `w`×`h` exactly that large.
    area: (&'static str, f64, f64, f64),
    /// The hole area, and a hole `w`×`h` exactly that large.
    hole: (&'static str, f64, f64, f64),
}

const METALS: [Metal; 5] = [
    Metal {
        deck: "met1",
        layer: "met1",
        width: ("m1.1", 0.14),
        space: ("m1.2", 0.14),
        wide: Some(("m1.3ab", 0.28)),
        area: ("m1.6", 0.083, 0.2, 0.415),
        hole: ("m1.7", 0.14, 0.35, 0.4),
    },
    Metal {
        deck: "met2",
        layer: "met2",
        width: ("m2.1", 0.14),
        space: ("m2.2", 0.14),
        wide: Some(("m2.3ab", 0.28)),
        area: ("m2.6", 0.0676, 0.26, 0.26),
        hole: ("m2.7", 0.14, 0.35, 0.4),
    },
    Metal {
        deck: "met3",
        layer: "met3",
        width: ("m3.1", 0.3),
        space: ("m3.2", 0.3),
        wide: Some(("m3.3cd", 0.4)),
        area: ("m3.6", 0.24, 0.3, 0.8),
        hole: ("m3.7", 0.2, 0.4, 0.5),
    },
    Metal {
        deck: "met4",
        layer: "met4",
        width: ("m4.1", 0.3),
        space: ("m4.2", 0.3),
        wide: Some(("m4.5ab", 0.4)),
        area: ("m4.4a", 0.24, 0.3, 0.8),
        hole: ("m4.7", 0.2, 0.4, 0.5),
    },
    Metal {
        deck: "met5",
        layer: "met5",
        width: ("m5.1", 1.6),
        space: ("m5.2", 1.6),
        wide: None,
        area: ("m5.4", 4.0, 2.0, 2.0),
        hole: ("m5.7", 0.14, 0.35, 0.4),
    },
];

fn metal(c: &Corpus<'_>, m: &Metal) {
    let (deck, l) = (m.deck, m.layer);
    let w = c.v(m.width.0, "min_width", m.width.1);
    let s = c.v(m.space.0, "min_space", m.space.1);
    c.v(m.space.0, "min_notch", m.space.1);
    let len = 5.0 * w.max(1.0);

    c.pair(
        deck,
        m.width.0,
        "narrow",
        vec![bx(l, 0.0, 0.0, w, len)],
        vec![bx(l, 0.0, 0.0, w - STEP, len)],
    );
    let apart = |gap: f64| vec![bx(l, 0.0, 0.0, w, len), bx(l, w + gap, 0.0, w, len)];
    c.pair(deck, m.space.0, "close", apart(s), apart(s - STEP));

    if let Some((id, v)) = m.wide {
        // Metal wider than 3 µm: what an opening by 1.5 µm keeps.
        let v = c.v(id, "min_space", v);
        let plate = 3.5;
        let beside = |gap: f64| {
            vec![
                bx(l, 0.0, 0.0, plate, plate),
                bx(l, plate + gap, 0.0, w, plate),
            ]
        };
        c.pair(deck, id, "wide", beside(v), beside(v - STEP));
        // Exactly 3 µm is not wider than 3 µm.
        c.pair(
            deck,
            id,
            "three",
            vec![
                bx(l, 0.0, 0.0, 3.0, 3.0),
                bx(l, 3.0 + v - STEP, 0.0, w, 3.0),
            ],
            vec![
                bx(l, 0.0, 0.0, 3.0 + STEP, 3.0 + STEP),
                bx(l, 3.0 + v, 0.0, w, 3.0),
            ],
        );
        // Corner to corner, the diagonal on the grid nearest the value from either side.
        let mut d = (v / 2.0_f64.sqrt() / STEP).ceil() * STEP;
        if (d - STEP) * 2.0_f64.sqrt() >= v {
            d -= STEP;
        }
        let corner = |d: f64| {
            vec![
                bx(l, 0.0, 0.0, plate, plate),
                bx(l, plate + d, plate + d, w, plate),
            ]
        };
        c.pair(deck, id, "corner", corner(d), corner(d - STEP));
        // A narrow wire leaving the plate cuts its wall into stretches shorter than
        // 3 µm; the plate is still wide, and a tip facing it reads the value.
        let tail = |gap: f64| {
            vec![
                bx(l, 0.0, 0.0, plate, plate),
                bx(l, plate, 1.0, 2.0, w),
                bx(l, plate + gap, 2.0, 2.0, w),
            ]
        };
        c.pair(deck, id, "tail", tail(v), tail(v - STEP));
    }

    let (id, a, aw, ah) = m.area;
    c.v(id, "min_area", a);
    assert!((aw * ah - a).abs() < 1e-9, "{id}: {aw} x {ah} is not {a}");
    c.pair(
        deck,
        id,
        "small",
        vec![bx(l, 0.0, 0.0, aw, ah)],
        vec![bx(l, 0.0, 0.0, aw, ah - STEP)],
    );

    // A hole inside a frame `wall` thick.
    let (id, a, hw, hh) = m.hole;
    c.v(id, "min_area", a);
    assert!((hw * hh - a).abs() < 1e-9, "{id}: {hw} x {hh} is not {a}");
    let wall = w.max(0.5);
    let framed = |hw: f64, hh: f64| {
        vec![
            bx(l, 0.0, 0.0, hw + 2.0 * wall, wall),
            bx(l, 0.0, wall + hh, hw + 2.0 * wall, wall),
            bx(l, 0.0, 0.0, wall, hh + 2.0 * wall),
            bx(l, wall + hw, 0.0, wall, hh + 2.0 * wall),
        ]
    };
    if hw < s {
        // A hole narrower than the metal's space is a notch whatever its area: met5's
        // 1.6 µm. The clean frame holds a hole one space across.
        c.pair(deck, id, "hole", framed(s, s), framed(hw, hh - STEP));
    } else {
        c.pair(deck, id, "hole", framed(hw, hh), framed(hw, hh - STEP));
    }
}

/// A contact or via between two metals: its size, its space, and the enclosure each
/// metal has to give it - all round (`metric: euclidian`) and, where the runset asks
/// one, on a pair of opposite sides.
struct Via {
    layer: &'static str,
    below: &'static str,
    above: &'static str,
    size: f64,
    /// The lower metal's deck rules on this via: deck, all-round id and value, the
    /// covering id, and the opposite-sides id and value.
    lower: Enclosure,
    upper: Enclosure,
}

struct Enclosure {
    deck: &'static str,
    all: Option<(&'static str, f64)>,
    cover: Option<&'static str>,
    opposite: Option<(&'static str, f64)>,
}

const VIAS: [Via; 5] = [
    Via {
        layer: "mcon",
        below: "li1",
        above: "met1",
        size: 0.17,
        lower: Enclosure {
            deck: "mcon",
            all: None,
            cover: Some("ct.4"),
            opposite: None,
        },
        upper: Enclosure {
            deck: "met1",
            all: Some(("791_m1.4", 0.03)),
            cover: Some("m1.4"),
            opposite: Some(("m1.5", 0.06)),
        },
    },
    Via {
        layer: "via",
        below: "met1",
        above: "met2",
        size: 0.15,
        lower: Enclosure {
            deck: "via",
            all: Some(("via.4a", 0.055)),
            cover: Some("via.4a_a"),
            opposite: Some(("via.5a", 0.085)),
        },
        upper: Enclosure {
            deck: "met2",
            all: Some(("m2.4", 0.055)),
            cover: Some("m2.4_a"),
            opposite: Some(("m2.5", 0.085)),
        },
    },
    Via {
        layer: "via2",
        below: "met2",
        above: "met3",
        size: 0.2,
        lower: Enclosure {
            deck: "via2",
            all: Some(("via2.4", 0.04)),
            cover: Some("via2.4_a"),
            opposite: Some(("via2.5", 0.085)),
        },
        upper: Enclosure {
            deck: "met3",
            all: Some(("m3.4", 0.065)),
            cover: Some("m3.4_a"),
            opposite: None,
        },
    },
    Via {
        layer: "via3",
        below: "met3",
        above: "met4",
        size: 0.2,
        lower: Enclosure {
            deck: "via3",
            all: Some(("via3.4", 0.06)),
            cover: Some("via3.4_a"),
            opposite: Some(("via3.5", 0.09)),
        },
        upper: Enclosure {
            deck: "met4",
            all: Some(("m4.3", 0.065)),
            cover: Some("m4.3_a"),
            opposite: None,
        },
    },
    Via {
        layer: "via4",
        below: "met4",
        above: "met5",
        size: 0.8,
        lower: Enclosure {
            deck: "via4",
            all: Some(("via4.4", 0.19)),
            cover: Some("via4.4_a"),
            opposite: None,
        },
        upper: Enclosure {
            deck: "met5",
            all: Some(("m5.3", 0.31)),
            cover: Some("m5.3_a"),
            opposite: None,
        },
    },
];

/// Room every metal leaves round a via unless the pattern is about that metal: past
/// every enclosure and wide enough for every metal's width and area.
const ROOM: f64 = 0.6;

/// The tail an enclosure pattern leaves below the via, for the metal's area: met5's
/// 4 µm² round a 0.8 µm via4.
const TAIL: f64 = 2.0;

/// A via `size` square at the origin with `metal` round it by `[left, right, bottom,
/// top]`.
fn landed(metal: &'static str, size: f64, [l, r, b, t]: [f64; 4]) -> Shape {
    super::Rect(metal, [-l, -b, size + r, size + t])
}

/// zeroarea.rb: a met1 polygon whose vertices all lie on one line, beside a plain square
/// (the good one draws the square only).
fn zero_area(c: &Corpus<'_>) {
    let square = || bx("met1", 0.0, 0.0, 1.0, 1.0);
    let line = super::Poly("met1", vec![(2.0, 0.0), (3.0, 0.0), (4.0, 0.0)]);
    c.pair(
        "zeroarea",
        "zero_area_shape",
        "line",
        vec![square()],
        vec![square(), line],
    );
}

/// m1.4a: in the legacy cells, met1 round an mcon by 0.005 all round (none on one side
/// in the bad one); 791_m1.4 is waived there.
fn legacy_mcon(c: &Corpus<'_>) {
    let e = c.v("m1.4a", "min_enclosure", 0.005);
    let at = |left: f64| {
        vec![
            bx("li1", -ROOM, -ROOM, 0.17 + 2.0 * ROOM, 0.17 + 2.0 * ROOM),
            bx("mcon", 0.0, 0.0, 0.17, 0.17),
            landed("met1", 0.17, [left, 0.2, 0.2, TAIL]),
        ]
    };
    c.pair_in(
        "met1",
        "m1.4a",
        "legacy",
        "s8fs_cmux4_fm",
        at(e),
        at(e - STEP),
    );
}

fn via(c: &Corpus<'_>, v: &Via) {
    let s = v.size;
    let cut = || bx(v.layer, 0.0, 0.0, s, s);
    // Both metals roomy: the via's own rules alone.
    let roomy = |m: &'static str| landed(m, s, [ROOM; 4]);

    for (e, metal, other) in [(&v.lower, v.below, v.above), (&v.upper, v.above, v.below)] {
        let opp = e.opposite.map(|(id, o)| (id, c.v(id, "min_enclosure", o)));
        // Margins on the sides an all-round pattern does not read: past the opposite
        // rule, and a long tail below so the metal's area holds.
        let side = opp.map_or(ROOM, |(_, o)| o.max(0.1));
        if let Some((id, a)) = e.all {
            let a = c.v(id, "min_enclosure", a);
            let at = |top: f64| {
                vec![
                    cut(),
                    landed(metal, s, [side, side, TAIL, top]),
                    roomy(other),
                ]
            };
            c.pair(e.deck, id, "short", at(a), at(a - STEP));
        }
        if e.deck == "met2" {
            // Under areaid.ce the via asks less of met2 all round.
            let a = c.v("m2.4_b", "min_enclosure", 0.045);
            let at = |top: f64| {
                vec![
                    bx("areaid.ce", -1.0, -1.0, 2.0, 2.0),
                    cut(),
                    landed(metal, s, [ROOM, ROOM, ROOM, top]),
                    roomy(other),
                ]
            };
            c.pair(e.deck, "m2.4_b", "core", at(a), at(a - STEP));
        }
        if let Some((id, o)) = opp {
            // One pair of opposite sides at the value, the other at the all-round
            // margin; the bad one is a step short on one side of the pair.
            let a = e.all.map_or(0.0, |(_, a)| a);
            let at = |left: f64| vec![cut(), landed(metal, s, [left, o, TAIL, a]), roomy(other)];
            c.pair(e.deck, id, "opposite", at(o), at(o - STEP));
        }
        if let Some(id) = e.cover {
            c.pair(
                e.deck,
                id,
                "uncovered",
                vec![cut(), roomy(metal), roomy(other)],
                vec![cut(), roomy(other)],
            );
        }
    }
}

fn li1(c: &Corpus<'_>) {
    let d = "li1";
    let w = c.v("li.1", "min_width", 0.17);
    c.pair(
        d,
        "li.1",
        "narrow",
        vec![bx("li1", 0.0, 0.0, w, 1.0)],
        vec![bx("li1", 0.0, 0.0, w - STEP, 1.0)],
    );
    let s = c.v("li.3", "min_space", 0.17);
    let apart = |gap: f64| vec![bx("li1", 0.0, 0.0, w, 1.0), bx("li1", w + gap, 0.0, w, 1.0)];
    c.pair(d, "li.3", "close", apart(s), apart(s - STEP));

    // A licon flush at top and bottom, enclosed left and right.
    let e = c.v("li.5", "min_enclosure", 0.08);
    let k = 0.17;
    let at = |left: f64| {
        vec![
            bx("licon1", 0.0, 0.0, k, k),
            super::Rect("li1", [-left, 0.0, k + 0.2, k]),
        ]
    };
    c.pair(d, "li.5", "opposite", at(e), at(e - STEP));
    // Short below and flush on the right where a column rises from the li, which runs on
    // to the right past the short side's corner (good) or past the top one (bad): only
    // a corner both of whose walls fall short is one.
    let short = e - STEP;
    let run = |below: bool| {
        let (lo, hi) = if below { (0.6, k) } else { (k, 0.6) };
        vec![
            bx("licon1", 0.0, 0.0, k, k),
            super::Rect("li1", [-0.2, -short, lo, 0.1]),
            super::Rect("li1", [-0.2, 0.1, hi, k + 0.2]),
        ]
    };
    c.pair(d, "li.5", "corner", run(true), run(false));

    let a = c.v("li.6", "min_area", 0.0561);
    assert!((0.17 * 0.33_f64 - a).abs() < 1e-9);
    c.pair(
        d,
        "li.6",
        "small",
        vec![bx("li1", 0.0, 0.0, 0.17, 0.33)],
        vec![bx("li1", 0.0, 0.0, 0.17, 0.325)],
    );

    // In the core: two bars and a narrow bar under areaid.ce.
    let core = || bx("areaid.ce", -1.0, -1.0, 3.0, 3.0);
    let s = c.v("li.7", "min_space", 0.14);
    let apart = |gap: f64| {
        vec![
            core(),
            bx("li1", 0.0, 0.0, 0.14, 1.0),
            bx("li1", 0.14 + gap, 0.0, 0.14, 1.0),
        ]
    };
    c.pair(d, "li.7", "close", apart(s), apart(s - STEP));
    let w = c.v("li.8", "min_width", 0.14);
    c.pair(
        d,
        "li.8",
        "narrow",
        vec![core(), bx("li1", 0.0, 0.0, w, 1.0)],
        vec![core(), bx("li1", 0.0, 0.0, w - STEP, 1.0)],
    );

    let w = c.v("MR_li.WID.4", "min_width", 0.29);
    c.pair(
        d,
        "MR_li.WID.4",
        "narrow",
        vec![bx("li1.res", 0.0, 0.0, w, 1.0)],
        vec![bx("li1.res", 0.0, 0.0, w - STEP, 1.0)],
    );
}

/// A via's own shape and space rules, and its seal-ring form.
struct Cut {
    deck: &'static str,
    layer: &'static str,
    /// The metal the via lands on, roomy, and the one above.
    under: &'static [&'static str],
    size: f64,
    bent: &'static str,
    width: &'static str,
    length: &'static str,
    space: (&'static str, f64),
    /// The seal-ring rules: width, maximum width, inside areaid.sl.
    ring: Option<(&'static str, &'static str, &'static str)>,
}

const CUTS: [Cut; 5] = [
    Cut {
        deck: "mcon",
        layer: "mcon",
        under: &["li1", "met1"],
        size: 0.17,
        bent: "ct.1",
        width: "ct.1_a",
        length: "ct.1_b",
        space: ("ct.2", 0.19),
        ring: Some(("ct.3", "ct.3_a", "ct.3_b")),
    },
    Cut {
        deck: "via",
        layer: "via",
        under: &["met1", "met2"],
        size: 0.15,
        bent: "via.1a",
        width: "via.1a_a",
        length: "via.1a_b",
        space: ("via.2", 0.17),
        ring: Some(("via.3", "via.3_a", "via.3_b")),
    },
    Cut {
        deck: "via2",
        layer: "via2",
        under: &["met2", "met3"],
        size: 0.2,
        bent: "via2.1a",
        width: "via2.1a_a",
        length: "via2.1a_b",
        space: ("via2.2", 0.2),
        ring: Some(("via2.3", "via2.3_a", "via2.3_b")),
    },
    Cut {
        deck: "via3",
        layer: "via3",
        under: &["met3", "met4"],
        size: 0.2,
        bent: "via3.1",
        width: "via3.1_a",
        length: "via3.1_b",
        space: ("via3.2", 0.2),
        ring: None,
    },
    Cut {
        deck: "via4",
        layer: "via4",
        under: &["met4", "met5"],
        size: 0.8,
        bent: "via4.1",
        width: "via4.1_a",
        length: "via4.1_b",
        space: ("via4.2", 0.8),
        ring: Some(("via4.3", "via4.3_a", "via4.3_b")),
    },
];

fn cut(c: &Corpus<'_>, k: &Cut) {
    let (d, l, s) = (k.deck, k.layer, k.size);
    // Metals round everything the pattern draws.
    let under = |x1: f64, y1: f64| -> Vec<Shape> {
        k.under
            .iter()
            .map(|&m| super::Rect(m, [-1.0, -1.0, x1 + 1.0, y1 + 1.0]))
            .collect()
    };
    let with = |mut shapes: Vec<Shape>, x1: f64, y1: f64| {
        shapes.extend(under(x1, y1));
        shapes
    };

    let w = c.v(k.width, "min_width", s);
    c.v(k.length, "max_length", s);
    c.pair(
        d,
        k.bent,
        "ell",
        with(vec![bx(l, 0.0, 0.0, s, s)], s, s),
        with(vec![ell(l, 0.0, 0.0, s, 2.0 * s)], 2.0 * s, 2.0 * s),
    );
    c.pair(
        d,
        k.width,
        "narrow",
        with(vec![bx(l, 0.0, 0.0, w, w)], w, w),
        with(vec![bx(l, 0.0, 0.0, w - STEP, w)], w, w),
    );
    c.pair(
        d,
        k.length,
        "long",
        with(vec![bx(l, 0.0, 0.0, s, s)], s, s),
        with(vec![bx(l, 0.0, 0.0, s, s + STEP)], s, s + STEP),
    );
    let (id, sp) = k.space;
    let sp = c.v(id, "min_space", sp);
    let apart = |gap: f64| {
        with(
            vec![bx(l, 0.0, 0.0, s, s), bx(l, s + gap, 0.0, s, s)],
            2.0 * s + gap,
            s,
        )
    };
    c.pair(d, id, "close", apart(sp), apart(sp - STEP));

    if let Some((width, max, sl)) = k.ring {
        let rw = c.v(
            width,
            "min_width",
            if l == "via4" {
                0.8
            } else if l == "mcon" {
                0.17
            } else {
                0.2
            },
        );
        c.v(max, "max_width", rw);
        let size = 4.0 * rw + 1.0;
        let sealed = |wall: f64, marked: bool| {
            let mut v = ring(l, 0.0, 0.0, size, wall);
            if marked {
                v.push(bx("areaid.sl", -0.5, -0.5, size + 1.0, size + 1.0));
            }
            with(v, size, size)
        };
        c.pair(d, width, "ring", sealed(rw, true), sealed(rw - STEP, true));
        c.pair(d, max, "ring", sealed(rw, true), sealed(rw + STEP, true));
        c.pair(d, sl, "ring", sealed(rw, true), sealed(rw, false));
    }
}

fn capm(c: &Corpus<'_>) {
    let d = "capm";
    let e = c.v("capm.3", "min_enclosure", 0.14);
    // A capm `w`×`h` at (x, y) on met3 round it by `m`.
    let cap = |x: f64, y: f64, w: f64, h: f64, m: f64| {
        vec![
            bx("capm", x, y, w, h),
            bx("met3", x - m, y - m, w + 2.0 * m, h + 2.0 * m),
        ]
    };
    let w = c.v("capm.1", "min_width", 1.0);
    c.pair(
        d,
        "capm.1",
        "narrow",
        cap(0.0, 0.0, w, 2.0, 0.5),
        cap(0.0, 0.0, w - STEP, 2.0, 0.5),
    );

    let s = c.v("capm.2a", "min_space", 0.84);
    let two = |gap: f64| {
        vec![
            bx("capm", 0.0, 0.0, 2.0, 2.0),
            bx("capm", 2.0 + gap, 0.0, 2.0, 2.0),
            bx("met3", -0.5, -0.5, 5.0 + gap, 3.0),
        ]
    };
    c.pair(d, "capm.2a", "close", two(s), two(s - STEP));

    // Bottom plates on two met3 each flush with its plate.
    let p = c.v("capm.2b", "min_space", 1.2);
    let plates = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, e);
        v.extend(cap(2.0 + 2.0 * e + gap, 0.0, 2.0, 2.0, e));
        v
    };
    c.pair(d, "capm.2b", "plates", plates(p), plates(p - STEP));

    let p = c.v("capm.2b_a", "min_space", 1.2);
    let beside = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, e);
        v.push(bx("met3", 2.0 + e + gap, -e, 0.5, 2.0 + 2.0 * e));
        v
    };
    c.pair(d, "capm.2b_a", "met3", beside(p), beside(p - STEP));

    let one_side = |m: f64| {
        vec![
            bx("capm", 0.0, 0.0, 2.0, 2.0),
            bx("met3", -0.5, -0.5, 2.0 + 0.5 + m, 3.0),
        ]
    };
    c.pair(d, "capm.3", "short", one_side(e), one_side(e - STEP));

    let v3 = 0.2;
    let around = |m: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, 0.5);
        v.push(bx("via3", 2.0 - m - v3, 0.9, v3, v3));
        v
    };
    let ve = c.v("capm.4", "min_enclosure", 0.14);
    c.pair(d, "capm.4", "short", around(ve), around(ve - STEP));

    let vs = c.v("capm.5", "min_space", 0.14);
    let near = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, 1.0);
        v.push(bx("via3", 2.0 + gap, 0.9, v3, v3));
        v
    };
    c.pair(d, "capm.5", "close", near(vs), near(vs - STEP));
    // A via drawn against the plate's edge is a space of nothing.
    c.pair(d, "capm.5", "abut", near(vs), near(0.0));

    let ms = c.v("capm.11", "min_space", 0.5);
    let bar = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, e);
        v.push(bx("met3", 2.0 + gap, -e, 0.5, 2.0 + 2.0 * e));
        v
    };
    c.pair(d, "capm.11", "met3", bar(ms), bar(ms - STEP));
}

fn cap2m(c: &Corpus<'_>) {
    let d = "cap2m";
    let e = c.v("cap2m.3_a", "min_enclosure", 0.14);
    let cap = |x: f64, y: f64, w: f64, h: f64, m: f64| {
        vec![
            bx("cap2m", x, y, w, h),
            bx("met4", x - m, y - m, w + 2.0 * m, h + 2.0 * m),
        ]
    };
    let w = c.v("cap2m.1", "min_width", 1.0);
    c.pair(
        d,
        "cap2m.1",
        "narrow",
        cap(0.0, 0.0, w, 2.0, 0.5),
        cap(0.0, 0.0, w - STEP, 2.0, 0.5),
    );

    let s = c.v("cap2m.2a", "min_space", 0.84);
    let two = |gap: f64| {
        vec![
            bx("cap2m", 0.0, 0.0, 2.0, 2.0),
            bx("cap2m", 2.0 + gap, 0.0, 2.0, 2.0),
            bx("met4", -0.5, -0.5, 5.0 + gap, 3.0),
        ]
    };
    c.pair(d, "cap2m.2a", "close", two(s), two(s - STEP));

    let p = c.v("cap2m.2b", "min_space", 1.2);
    let plates = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, e);
        v.extend(cap(2.0 + 2.0 * e + gap, 0.0, 2.0, 2.0, e));
        v
    };
    c.pair(d, "cap2m.2b", "plates", plates(p), plates(p - STEP));

    let one_side = |m: f64| {
        vec![
            bx("cap2m", 0.0, 0.0, 2.0, 2.0),
            bx("met4", -0.5, -0.5, 2.0 + 0.5 + m, 3.0),
        ]
    };
    c.pair(d, "cap2m.3_a", "short", one_side(e), one_side(e - STEP));

    let v4 = 0.8;
    let around = |m: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, 0.5);
        v.push(bx("via4", 2.0 - m - v4, 0.6, v4, v4));
        v
    };
    let ve = c.v("cap2m.4", "min_enclosure", 0.2);
    c.pair(d, "cap2m.4", "short", around(ve), around(ve - STEP));

    let vs = c.v("cap2m.5", "min_space", 0.2);
    let near = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, 1.5);
        v.push(bx("via4", 2.0 + gap, 0.6, v4, v4));
        v
    };
    c.pair(d, "cap2m.5", "close", near(vs), near(vs - STEP));
    // A via drawn against the plate's edge is a space of nothing.
    c.pair(d, "cap2m.5", "abut", near(vs), near(0.0));

    let ms = c.v("cap2m.11", "min_space", 0.5);
    let bar = |gap: f64| {
        let mut v = cap(0.0, 0.0, 2.0, 2.0, e);
        v.push(bx("met4", 2.0 + gap, -e, 0.5, 2.0 + 2.0 * e));
        v
    };
    c.pair(d, "cap2m.11", "met4", bar(ms), bar(ms - STEP));
}

fn pad(c: &Corpus<'_>) {
    let s = c.v("pad.2", "min_space", 1.27);
    let two = |gap: f64| {
        vec![
            bx("pad", 0.0, 0.0, 5.0, 5.0),
            bx("pad", 5.0 + gap, 0.0, 5.0, 5.0),
        ]
    };
    c.pair("pad", "pad.2", "close", two(s), two(s - STEP));
    c.pair(
        "pad",
        "moduleCut.1",
        "marker",
        vec![bx("met1", 0.0, 0.0, 1.0, 1.0)],
        vec![
            bx("met1", 0.0, 0.0, 1.0, 1.0),
            bx("areaid.mt", 0.0, 0.0, 1.0, 1.0),
        ],
    );
}

fn density(c: &Corpus<'_>) {
    for (id, metal, fill, pct) in [
        ("li1.pd.1d", "li1", "li1.fill", 60.0),
        ("m1.pd.1d", "met1", "met1.fill", 60.0),
        ("m2.pd.1d", "met2", "met2.fill", 60.0),
        ("m3.pd.1d", "met3", "met3.fill", 60.0),
        ("m4.pd.1d", "met4", "met4.fill", 60.0),
        ("m5.pd.1d", "met5", "met5.fill", 76.0),
    ] {
        let pct = c.v(id, "max_density", pct);
        // A 20 µm boundary, the drawing over the lower part and fill over the rest of
        // the share; a step of drawing more is past it.
        let side = 20.0;
        let at = |extra: f64| {
            let h = side * pct / 100.0;
            vec![
                bx("prBoundary", 0.0, 0.0, side, side),
                bx(metal, 0.0, 0.0, side, h / 2.0 + extra),
                bx(fill, 0.0, h / 2.0 + extra, side, h / 2.0),
            ]
        };
        c.pair("density", id, "dense", at(0.0), at(0.05));
        // The same share in eight strips, the last a step taller in the bad one: the
        // drawing, the fill and each other datatype the deck reads with the drawing.
        let strips = |extra: f64| {
            let h = side * pct / 100.0 / 8.0;
            let others = ["pin", "obs", "res", "short", "block", "fillalt"]
                .map(|d| &*Box::leak(format!("{metal}.{d}").into_boxed_str()));
            let mut v = vec![bx("prBoundary", 0.0, 0.0, side, side)];
            for (i, l) in [metal, fill].into_iter().chain(others).enumerate() {
                let top = if i == 7 { extra } else { 0.0 };
                v.push(Rect(l, [0.0, i as f64 * h, side, (i + 1) as f64 * h + top]));
            }
            v
        };
        c.pair("density", id, "datatypes", strips(0.0), strips(0.05));
    }
}

fn floating(c: &Corpus<'_>) {
    for (id, metal, via) in [
        ("m1.x", "met1", "mcon"),
        ("m2.x", "met2", "via"),
        ("m3.x", "met3", "via2"),
        ("m4.x", "met4", "via3"),
        ("m5.x", "met5", "via4"),
    ] {
        let m = || bx(metal, 0.0, 0.0, 3.0, 3.0);
        c.pair(
            "floating",
            id,
            "alone",
            vec![m(), bx(via, 1.0, 1.0, 0.8, 0.8)],
            vec![m()],
        );
    }
}
