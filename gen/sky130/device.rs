// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Magic's device rules, on the device types the layout reads as: each pattern draws
//! the drawn layers that make the type (diffusion or tap, its implant, the well, the
//! high-voltage marker), the implants flush with the diffusion they type.

use super::{Corpus, STEP, Shape, Shape::Poly, Shape::Rect, bx};

pub(super) fn generate(c: &Corpus<'_>) {
    devdiff(c);
    devgate(c);
    devwell(c);
    devlicon(c);
    devpoly(c);
    devlu(c);
    devmisc(c);
    devdir(c);
    devmet(c);
}

/// A `w`×`h` diffusion or tap at (x, y) under `marks`, each drawn over it exactly.
fn typed(l: &'static str, marks: &[&'static str], x: f64, y: f64, w: f64, h: f64) -> Vec<Shape> {
    let mut v = vec![bx(l, x, y, w, h)];
    v.extend(marks.iter().map(|m| bx(m, x, y, w, h)));
    v
}

/// `shapes` under the SRAM core marker, which the device decks read off: what a rule
/// reports of them drawn in the periphery, it leaves alone in the core.
fn in_core(mut shapes: Vec<Shape>) -> Vec<Shape> {
    shapes.push(Rect("areaid.ce", [-5.0, -5.0, 10.0, 10.0]));
    shapes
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
    let near = || off_well(NDIFF, c.v("difftap.9", "min_space", 0.34) - STEP);
    c.pair(d, "difftap.9", "incore", in_core(near()), near());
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

/// A transistor's layers: the marks over its diffusion, and whether it sits in an n-well.
type Kind = (&'static [&'static str], bool);

const K_N: Kind = (&["nsdm"], false);
const K_P: Kind = (&["psdm"], true);
const K_PLVT: Kind = (&["psdm", "lvtn"], true);
const K_PHVT: Kind = (&["psdm", "hvtp"], true);
const K_SCN: Kind = (&["nsdm", "areaid.sc"], false);
const K_CORE: Kind = (&["nsdm", "areaid.ce"], false);
const K_PPU: Kind = (&["psdm", "hvtp", "areaid.ce"], true);
const K_SONOS: Kind = (&["nsdm", "lvtn", "tunm"], false);
const K_MVN: Kind = (&["nsdm", "hvi"], false);
const K_MVP: Kind = (&["psdm", "hvi"], true);

/// A gate `l` long on a `w` wide diffusion, with `sl` and `sr` of diffusion left and
/// right of it and the poly `cap` past it top and bottom.
#[derive(Clone, Copy)]
struct Fet {
    kind: Kind,
    l: f64,
    w: f64,
    sl: f64,
    sr: f64,
    cap: f64,
}

impl Fet {
    fn lv(kind: Kind) -> Self {
        Fet {
            kind,
            l: 0.15,
            w: 0.42,
            sl: 0.5,
            sr: 0.5,
            cap: 0.13,
        }
    }

    fn mv(kind: Kind) -> Self {
        Fet {
            l: 0.5,
            ..Fet::lv(kind)
        }
    }

    fn draw(self) -> Vec<Shape> {
        let len = self.sl + self.l + self.sr;
        let mut v = typed("diff", self.kind.0, 0.0, 0.0, len, self.w);
        v.push(bx(
            "poly",
            self.sl,
            -self.cap,
            self.l,
            self.w + 2.0 * self.cap,
        ));
        if self.kind.1 {
            v.push(bx("nwell", -1.0, -1.0, len + 2.0, self.w + 2.0));
        }
        v
    }

    /// With a contact `gap` left of the gate.
    fn contact(self, gap: f64) -> Vec<Shape> {
        let mut v = self.draw();
        v.extend(licon(self.sl - gap - 0.17, (self.w - 0.17) / 2.0));
        v
    }
}

/// A contact at (x, y) under li, which magic needs to read it as one.
fn licon(x: f64, y: f64) -> Vec<Shape> {
    vec![bx("licon1", x, y, 0.17, 0.17), bx("li1", x, y, 0.17, 0.17)]
}

/// A poly pad with its contact, and a diffusion `gap` right of the contact.
fn pc_beside(t: (&'static str, &[&'static str]), well: bool, gap: f64) -> Vec<Shape> {
    let mut v = licon(0.08, 0.08);
    v.push(bx("poly", 0.0, 0.0, 0.33, 0.33));
    v.extend(at(t, 0.25 + gap, 0.0, 1.0, 1.0));
    if well {
        v.push(bx("nwell", 0.25 + gap - 1.0, -1.0, 3.0, 3.0));
    }
    v
}

/// A varactor: poly across an n-tap in the n-well, its contact `gap` left of the gate.
fn varactor(marks: &[&'static str], gap: f64) -> Vec<Shape> {
    let mut v = typed("tap", marks, 0.0, 0.0, 2.0, 0.6);
    v.push(bx("poly", 1.0, -0.13, 0.5, 0.86));
    v.push(bx("nwell", -1.0, -1.0, 4.0, 2.6));
    v.extend(licon(1.0 - gap - 0.17, 0.215));
    v
}

fn devgate(c: &Corpus<'_>) {
    let d = "devgate";
    const CORE: &str = "devcore";
    const LV: &str = "diffContactLvPeri";
    let l = c.v("poly.1b", "min_width", 0.35);
    let lvt = |l| {
        Fet {
            l,
            ..Fet::lv(K_PLVT)
        }
        .draw()
    };
    c.pair(d, "poly.1b", "short", lvt(l), lvt(l - STEP));

    for (case, f, layers) in [
        ("n", Fet::lv(K_N), ["nDiffPastGate", "nFetsPoly7Peri"]),
        ("p", Fet::lv(K_P), ["pDiffPastGate", "pFetsPoly7Peri"]),
        (
            "mvn",
            Fet::mv(K_MVN),
            ["mvnDiffPastGate", "mvnFetsPoly7Peri"],
        ),
        ("mvp", Fet::mv(K_MVP), ["mvpDiffPastGate", "pGateMvPeri"]),
    ] {
        let s = c.vl("poly.7", "min_enclosure", &layers, 0.25);
        let g = |s| Fet { sr: s, ..f }.draw();
        c.pair(d, "poly.7", case, g(s), g(s - STEP));
    }
    // The core's transistors are devcore's: the device decks read off the marker.
    for (deck, case, f, layer, v) in [
        (d, "std", Fet::lv(K_N), "fetsStdPeri", 0.13),
        (d, "sc", Fet::lv(K_SCN), "fetsSpecialPeri", 0.13),
        (d, "sonos", Fet::lv(K_SONOS), "nsonosPeri", 0.11),
        (CORE, "core", Fet::lv(K_CORE), "fetsCe", 0.11),
    ] {
        let e = c.vl("poly.8", "min_enclosure", &["polyPastGate", layer], v);
        let g = |cap| Fet { cap, ..f }.draw();
        c.pair(deck, "poly.8", case, g(e), g(e - STEP));
    }

    // A gate that steps across the diffusion, against a straight one.
    c.v("poly.11", "no_corner", 0.0);
    let wide = Fet {
        w: 1.0,
        ..Fet::lv(K_N)
    };
    let mut stepped = typed("diff", K_N.0, 0.0, 0.0, 1.25, 1.0);
    stepped.push(Poly(
        "poly",
        vec![
            (0.5, -0.13),
            (0.65, -0.13),
            (0.65, 0.5),
            (0.75, 0.5),
            (0.75, 1.13),
            (0.6, 1.13),
            (0.6, 0.5),
            (0.5, 0.5),
        ],
    ));
    c.pair(d, "poly.11", "step", wide.draw(), stepped);

    for (case, f, layer) in [
        ("mvn", Fet::mv(K_MVN), "mvnGateLPeri"),
        ("mvp", Fet::mv(K_MVP), "pGateMvPeri"),
    ] {
        let l = c.vl("poly.13", "min_gate_length", &[layer, "poly"], 0.5);
        let g = |l| Fet { l, ..f }.draw();
        c.pair(d, "poly.13", case, g(l), g(l - STEP));
    }
    let l = c.vl("poly.13", "min_gate_length", &["mvvarPeri", "poly"], 0.5);
    let mvvar = |l: f64| {
        let mut v = typed("tap", &["nsdm", "hvi"], 0.0, 0.0, 2.0, 0.6);
        v.push(bx("poly", 0.75, -0.13, l, 0.86));
        v.push(bx("nwell", -1.0, -1.0, 4.0, 2.6));
        v
    };
    c.pair(d, "poly.13", "mvvar", mvvar(l), mvvar(l - STEP));

    for (deck, case, f, layer, v) in [
        (d, "std", Fet::lv(K_N), "fetsStdPeri", 0.42),
        (d, "sc", Fet::lv(K_SCN), "fetsSpecialPeri", 0.36),
        (CORE, "core", Fet::lv(K_CORE), "nfetCore", 0.21),
        (d, "sonos", Fet::lv(K_SONOS), "nsonosPeri", 0.21),
        (CORE, "ppu", Fet::lv(K_PPU), "ppu", 0.14),
    ] {
        let w = c.vl("difftap.2", "min_gate_length", &[layer, "diffTap"], v);
        let g = |w| Fet { w, ..f }.draw();
        c.pair(deck, "difftap.2", case, g(w), g(w - STEP));
    }

    let g = c.v("licon.9", "min_space", 0.235);
    let p = |g| pc_beside(PDIFF, true, g);
    c.pair(d, "licon.9", "pdiff", p(g), p(g - STEP));
    let g = c.v("licon.14", "min_space", 0.19);
    let n = |g| pc_beside(NDIFF, false, g);
    c.pair(d, "licon.14", "ndiff", n(g), n(g - STEP));
    c.pair(d, "licon.14", "incore", in_core(n(g - STEP)), n(g - STEP));

    let g = c.v("licon.10", "min_space", 0.25);
    c.pair(
        d,
        "licon.10",
        "var",
        varactor(&["nsdm"], g),
        varactor(&["nsdm"], g - STEP),
    );
    let mv = |g| varactor(&["nsdm", "hvi"], g);
    c.pair(d, "licon.10", "mvvar", mv(g), mv(g - STEP));

    for (deck, case, f, contact, layer, v) in [
        (d, "lv", Fet::lv(K_N), LV, "fetsLvContactPeri", 0.055),
        (d, "hvt", Fet::lv(K_PHVT), LV, "fetsLvContactPeri", 0.055),
        (d, "sc", Fet::lv(K_SCN), LV, "fetsSpecialPeri", 0.05),
        (
            CORE,
            "core",
            Fet::lv(K_CORE),
            "diffContactLv",
            "nfetCore",
            0.04,
        ),
        (CORE, "ppu", Fet::lv(K_PPU), "diffContactLv", "ppu", 0.04),
        (d, "sonos", Fet::lv(K_SONOS), LV, "nsonosPeri", 0.075),
    ] {
        let g = c.vl("licon.11", "min_space", &[contact, layer], v);
        c.pair(deck, "licon.11", case, f.contact(g), f.contact(g - STEP));
    }
    // In the core the gate is a core transistor, and devcore's to check.
    let near = || Fet::lv(K_N).contact(0.055 - STEP);
    c.pair(d, "licon.11", "incore", in_core(near()), near());
    let short = || {
        Fet {
            sr: 0.25 - STEP,
            ..Fet::lv(K_N)
        }
        .draw()
    };
    c.pair(d, "poly.7", "incore", in_core(short()), short());
    let g = c.vl(
        "licon.11",
        "min_space",
        &["diffContactMvPeri", "mvnfetPeri"],
        0.055,
    );
    let f = Fet::mv(K_MVN);
    c.pair(d, "licon.11", "mv", f.contact(g), f.contact(g - STEP));
}

/// A contacted 0.6 µm n-tap at (x, y) under `marks`.
fn ntap(marks: &[&'static str], x: f64, y: f64) -> Vec<Shape> {
    let mut v = typed("tap", marks, x, y, 0.6, 0.6);
    v.extend(licon(x + 0.215, y + 0.215));
    v
}

/// An n-well over [x0, x1] × [y0, y1], 1.2 µm taller to hold its tap.
fn well(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Shape> {
    let mut v = ntap(&["nsdm"], x0 + 0.3, y1 + 0.3);
    v.push(Rect("nwell", [x0, y0, x1, y1 + 1.2]));
    v
}

/// A 1.4 µm MV n-well at x, under hvi, with its tap.
fn mv_well(x: f64) -> Vec<Shape> {
    let mut v = ntap(&["nsdm", "hvi"], x + 0.4, 0.4);
    v.push(bx("nwell", x, 0.0, 1.4, 1.4));
    v.push(bx("hvi", x, 0.0, 1.4, 1.4));
    v
}

/// A deep n-well over [x0, x1] × [y0, y1] in its n-well ring, `out` past it and 1.03
/// inside, with the ring's tap on the left.
fn dnwell_ring(x0: f64, y0: f64, x1: f64, y1: f64, out: f64) -> Vec<Shape> {
    let mut v = vec![Rect("dnwell", [x0, y0, x1, y1])];
    v.extend(super::frame(
        "nwell",
        x0 - out,
        y0 - out,
        x1 + out,
        y1 + out,
        out + 1.03,
    ));
    v.extend(ntap(&["nsdm"], x0 - out + 0.3, (y0 + y1) / 2.0 - 0.3));
    v
}

/// Two gates on one diffusion under `implant`, `gap` apart: the left one under `left`,
/// the right one under `right` (each 0.18 past its gate), in a tapped n-well if `well`.
fn two_gates(
    implant: &'static str,
    left: &'static str,
    right: Option<&'static str>,
    nwell: bool,
    gap: f64,
) -> Vec<Shape> {
    let x2 = 0.65 + gap;
    let len = x2 + 0.65;
    let mut v = typed("diff", &[implant], 0.0, 0.0, len, 0.42);
    v.push(bx("poly", 0.5, -0.13, 0.15, 0.68));
    v.push(bx("poly", x2, -0.13, 0.15, 0.68));
    v.push(bx(left, 0.32, -0.2, 0.51, 0.82));
    if let Some(r) = right {
        v.push(bx(r, x2 - 0.18, -0.2, 0.51, 0.82));
    }
    if nwell {
        v.extend(well(-1.0, -1.0, len + 1.0, 1.42));
    }
    v
}

fn devwell(c: &Corpus<'_>) {
    let d = "devwell";
    c.v("nwell.4", "forbidden", 0.0);
    let mut bare = vec![bx("nwell", 0.0, 0.0, 1.2, 2.4)];
    bare.extend(at(NTAP, 0.3, 1.5, 0.6, 0.6));
    c.pair(d, "nwell.4", "tap", well(0.0, 0.0, 1.2, 1.2), bare);

    c.v("nwell.5a", "forbidden", 0.0);
    c.pair(
        d,
        "nwell.5a",
        "ring",
        dnwell_ring(0.0, 0.0, 4.0, 4.0, 0.4),
        dnwell_ring(0.0, 0.0, 4.0, 4.0, 0.4 - STEP),
    );

    let g = c.v("nwell.7", "min_space", 4.5);
    let near = |g: f64| {
        let mut v = dnwell_ring(0.0, 0.0, 4.0, 4.0, 0.4);
        v.extend(well(4.0 + g, 0.0, 5.2 + g, 1.2));
        v
    };
    c.pair(d, "nwell.7", "dnwell", near(g), near(g - STEP));

    let g = c.v("nwell.8", "min_space", 2.0);
    let mvmv = |g| {
        let mut v = mv_well(0.0);
        v.extend(mv_well(1.4 + g));
        v
    };
    c.pair(d, "nwell.8", "mv", mvmv(g), mvmv(g - STEP));
    let mvlv = |g| {
        let mut v = mv_well(0.0);
        v.extend(well(1.4 + g, 0.0, 2.6 + g, 0.2));
        v
    };
    c.pair(d, "nwell.8", "lv", mvlv(g), mvlv(g - STEP));
    c.v("nwell.8", "min_notch", 2.0);
    let notch = |g: f64| {
        let mut v = mv_well(0.0);
        v.push(bx("nwell", 0.0, 1.4, 2.8 + g, 1.0));
        v.push(bx("nwell", 1.4 + g, 0.0, 1.4, 1.4));
        v.push(bx("hvi", 0.0, 0.0, 2.8 + g, 2.4));
        v
    };
    c.pair(d, "nwell.8", "notch", notch(g), notch(g - STEP));

    // A p-diffusion right of the deep n-well, in the ring's n-well.
    c.v("dnwell.5", "forbidden", 0.0);
    let straddle = |x: f64| {
        let mut v = dnwell_ring(0.0, 0.0, 4.0, 4.0, 1.0);
        v.extend(at(PDIFF, x, 1.5, 0.5, 1.0));
        v
    };
    c.pair(
        d,
        "dnwell.5",
        "pdiff",
        straddle(4.02),
        straddle(4.02 - STEP),
    );

    // A SONOS transistor in a deep n-well and a cell boundary, then out of each.
    let sonos = |dnwell: bool, boundary: bool| {
        let mut v = Fet::lv(K_SONOS).draw();
        if dnwell {
            v.extend(dnwell_ring(-2.5, -2.5, 3.65, 2.92, 0.4));
        }
        if boundary {
            v.push(Rect("prBoundary", [-4.0, -4.0, 5.0, 4.5]));
        }
        v
    };
    c.v("tunm.6a", "forbidden", 0.0);
    c.pair(
        d,
        "tunm.6a",
        "dnwell",
        sonos(true, true),
        sonos(false, true),
    );
    c.v("tunm.8", "forbidden", 0.0);
    c.pair(
        d,
        "tunm.8",
        "boundary",
        sonos(true, true),
        sonos(true, false),
    );

    c.v("hvi.5", "forbidden", 0.0);
    let hvi = |g: f64| {
        let mut v = vec![bx("hvi", 0.0, 0.0, 1.0, 1.0)];
        v.extend(well(1.0 + g, 0.0, 2.2 + g, 0.0));
        v
    };
    c.pair(d, "hvi.5", "lvnwell", hvi(0.7), hvi(0.7 - STEP));

    let g = c.vl(
        "hvtp.4",
        "min_space",
        &["hvtpDevsPeri", "pfetsNoHvtPeri"],
        0.36,
    );
    let p = |g| two_gates("psdm", "hvtp", None, true, g);
    c.pair(d, "hvtp.4", "pfet", p(g), p(g - STEP));
    let g = c.v("lvtn.3a", "min_space", 0.36);
    let n = |g| two_gates("nsdm", "lvtn", None, false, g);
    c.pair(d, "lvtn.3a", "nfet", n(g), n(g - STEP));
    let g = c.v("lvtn.9", "min_space", 0.74);
    let p = |g| two_gates("psdm", "lvtn", Some("hvtp"), true, g);
    c.pair(d, "lvtn.9", "hvtp", p(g), p(g - STEP));
}

/// A 1 µm square of `t` with a contact `x` from its left and `y` from its bottom, in a
/// well when `well`; `h` sets its height.
fn contact_in(
    t: (&'static str, &[&'static str]),
    well: bool,
    h: f64,
    x: f64,
    y: f64,
) -> Vec<Shape> {
    let mut v = at(t, 0.0, 0.0, 1.0, h);
    v.extend(licon(x, y));
    if well {
        v.push(bx("nwell", -1.0, -1.0, 3.0, h + 2.0));
    }
    v
}

/// A tap `a` butted to the left of a diffusion `b`, each 1 µm square, with a contact
/// on the tap `gap` left of the junction and, when `bc` is given, one on the diffusion
/// that far right of it.
fn butted(
    a: (&'static str, &[&'static str]),
    b: (&'static str, &[&'static str]),
    well: bool,
    gap: f64,
    bc: Option<f64>,
) -> Vec<Shape> {
    let mut v = at(a, 0.0, 0.0, 1.0, 1.0);
    v.extend(at(b, 1.0, 0.0, 1.0, 1.0));
    v.extend(licon(1.0 - gap - 0.17, 0.415));
    if let Some(g) = bc {
        v.extend(licon(1.0 + g, 0.415));
    }
    if well {
        v.push(bx("nwell", -1.0, -1.0, 4.0, 3.0));
    }
    v
}

/// A precision resistor's poly `w` wide, its head `head` long below the body.
fn prec_head(w: f64, head: f64) -> Vec<Shape> {
    vec![
        bx("poly", 0.0, 0.0, w, head + 2.0),
        bx("poly.res", 0.0, head, w, 2.0),
        bx("rpm", -0.2, -0.2, w + 0.4, head + 2.4),
        bx("psdm", -0.2, -0.2, w + 0.4, head + 2.4),
    ]
}

fn devlicon(c: &Corpus<'_>) {
    let d = "devlicon";
    // The head is the poly off the resistor and 0.08 into it.
    let w = c.v("licon.1b", "min_width", 0.35);
    c.pair(
        d,
        "licon.1b",
        "narrow",
        prec_head(w, 2.5),
        prec_head(w - STEP, 2.5),
    );
    let a = c.v("licon.1c", "min_area", 0.7);
    let h = a / 0.35 - 0.08;
    c.pair(
        d,
        "licon.1c",
        "short",
        prec_head(0.35, h),
        prec_head(0.35, h - STEP),
    );

    // An n-diffusion contact and a p-tap contact either side of a butted junction.
    let g = c.v("licon.2", "min_space", 0.17);
    let np = |g: f64| butted(PTAP, NDIFF, false, 0.085, Some(g - 0.085));
    c.pair(d, "licon.2", "butted", np(g), np(g - STEP));

    let e = c.v("licon.5a", "min_enclosure", 0.04);
    for (case, t, well) in [
        ("n", NDIFF, false),
        ("p", PDIFF, true),
        ("mvn", MVNDIFF, false),
        ("mvp", MVPDIFF, true),
    ] {
        let f = |e| contact_in(t, well, 1.0, e, 0.415);
        c.pair(d, "licon.5a", case, f(e), f(e - STEP));
    }
    let f = |e| contact_in(NDIFF, false, 1.0, e, 0.415);
    c.pair(d, "licon.5a", "incore", in_core(f(e - STEP)), f(e - STEP));
    // A contact beside the core, on a diffusion that runs on into it: the marker ends
    // 0.01 short of the contact, and the diffusion under it still encloses the contact.
    let beside_core = |e: f64| {
        let mut v = f(e);
        v.push(Rect("areaid.ce", [-1.0, -1.0, e - 0.01, 2.0]));
        v
    };
    c.pair(
        d,
        "licon.5a",
        "atcore",
        beside_core(e),
        beside_core(e - STEP),
    );
    // Near the left end, and as far from top and bottom as the diffusion allows.
    let e = c.v("licon.5c", "min_enclosure", 0.06);
    for (case, t, well) in [("n", NDIFF, false), ("p", PDIFF, true)] {
        let f = |e| contact_in(t, well, 0.17 + 0.06 + e, 0.05, 0.06);
        c.pair(d, "licon.5c", case, f(e), f(e - STEP));
    }

    let g = c.v("licon.5b", "min_space", 0.06);
    let p = |g| butted(PTAP, NDIFF, false, g, None);
    c.pair(d, "licon.5b", "ptap", p(g), p(g - STEP));
    let n = |g| butted(NTAP, PDIFF, true, g, None);
    c.pair(d, "licon.5b", "ntap", n(g), n(g - STEP));

    let e = c.v("licon.7", "min_enclosure", 0.12);
    for (case, t, well) in [("ntap", NTAP, true), ("ptap", PTAP, false)] {
        let f = |e| contact_in(t, well, 0.17 + 0.12 + e, 0.1, 0.12);
        c.pair(d, "licon.7", case, f(e), f(e - STEP));
    }

    // A tap with its contact, then without; the n-tap in its well.
    c.v("licon.16", "forbidden", 0.0);
    for (case, t, well) in [("ntap", NTAP, true), ("ptap", PTAP, false)] {
        let mut bare = at(t, 0.0, 0.0, 1.0, 1.0);
        if well {
            bare.push(bx("nwell", -1.0, -1.0, 3.0, 3.0));
        }
        c.pair(
            d,
            "licon.16",
            case,
            contact_in(t, well, 1.0, 0.415, 0.415),
            bare,
        );
    }

    let pc_npc = |h: f64, x: f64, y: f64, e: f64| {
        let mut v = vec![bx("poly", 0.0, 0.0, 1.0, h)];
        v.extend(licon(x, y));
        v.push(Rect("npc", [x - e, y - e, x + 0.17 + e, y + 0.17 + e]));
        v
    };
    let pc = |h: f64, x: f64, y: f64| pc_npc(h, x, y, 0.1);
    let e = c.v("licon.8", "min_enclosure", 0.05);
    let near = || pc(1.0, e - STEP, 0.415);
    c.pair(d, "licon.8", "incore", in_core(near()), near());
    c.pair(
        d,
        "licon.8",
        "pad",
        pc(1.0, e, 0.415),
        pc(1.0, e - STEP, 0.415),
    );
    let e = c.v("licon.8a", "min_enclosure", 0.08);
    c.pair(
        d,
        "licon.8a",
        "pad",
        pc(0.17 + 0.08 + e, 0.05, 0.08),
        pc(0.17 + 0.08 + e - STEP, 0.05, 0.08),
    );
    // Magic draws the NPC itself on writing GDS and reads none; the manual asks it of
    // the drawing.
    let e = c.v("licon.15", "min_enclosure", 0.1);
    let npc = |e: f64| pc_npc(1.0, 0.415, 0.415, e);
    c.pair(d, "licon.15", "npc", npc(e), npc(e - STEP));
}

/// A 1 µm square of `t` at x, in an n-well when `well`.
fn square(t: (&'static str, &[&'static str]), well: bool, x: f64) -> Vec<Shape> {
    let mut v = at(t, x, 0.0, 1.0, 1.0);
    if well {
        v.push(bx("nwell", x - 1.0, -1.0, 3.0, 3.0));
    }
    v
}

/// A 0.15 µm poly line 1 µm long, `gap` left of a square of `t`.
fn poly_beside(t: (&'static str, &[&'static str]), well: bool, gap: f64) -> Vec<Shape> {
    let mut v = square(t, well, 0.15 + gap);
    v.push(bx("poly", 0.0, 0.0, 0.15, 1.0));
    v
}

/// A 2 µm resistor body 0.35 wide under `marks`, poly.res over it.
fn resistor(marks: &[&'static str]) -> Vec<Shape> {
    let mut v = vec![
        bx("poly", 0.0, 0.0, 0.35, 2.0),
        bx("poly.res", 0.0, 0.0, 0.35, 2.0),
    ];
    v.extend(marks.iter().map(|m| bx(m, -0.2, -0.2, 0.75, 2.4)));
    v
}

const XHR: &[&str] = &["rpm", "psdm", "npc"];

/// `extra` right of a P+ precision resistor, `gap` from the poly.
fn beside_res(extra: Vec<Shape>) -> Vec<Shape> {
    let mut v = resistor(XHR);
    v.extend(extra);
    v
}

/// A tap `tap` butted left of a diffusion `diff`, each 1 µm square, the diffusion 0.4
/// taller `step` right of the junction when `diff_steps`, else the tap 0.4 taller
/// `step` left of it.
fn junction(
    tap: (&'static str, &[&'static str]),
    diff: (&'static str, &[&'static str]),
    well: bool,
    diff_steps: bool,
    step: f64,
) -> Vec<Shape> {
    let mut v = at(tap, 0.0, 0.0, 1.0, 1.0);
    v.extend(at(diff, 1.0, 0.0, 1.0, 1.0));
    if diff_steps {
        v.extend(at(diff, 1.0 + step, 1.0, 1.0 - step, 0.4));
    } else {
        v.extend(at(tap, 0.0, 1.0, 1.0 - step, 0.4));
    }
    if well {
        v.push(bx("nwell", -1.0, -1.0, 4.0, 3.4));
    }
    v
}

fn devpoly(c: &Corpus<'_>) {
    let d = "devpoly";
    let g = c.v("poly.4", "min_space", 0.075);
    let f = |g| poly_beside(NDIFF, false, g);
    c.pair(d, "poly.4", "side", f(g), f(g - STEP));
    c.pair(d, "poly.4", "incore", in_core(f(g - STEP)), f(g - STEP));
    // A transistor's poly meets its diffusion at the gate's corners; a poly square off
    // the diffusion's corner does not.
    let corner = |g: f64| {
        let mut v = Fet::lv(K_N).draw();
        v.push(bx("poly", -g - 0.3, -g - 0.3, 0.3, 0.3));
        v
    };
    let diag = g / std::f64::consts::SQRT_2;
    c.pair(
        d,
        "poly.4",
        "corner",
        corner(0.055),
        corner((diag / STEP).floor() * STEP),
    );

    let g = c.v("poly.5", "min_space", 0.055);
    for (case, t, well) in [("ntap", NTAP, true), ("ptap", PTAP, false)] {
        let f = |g| poly_beside(t, well, g);
        c.pair(d, "poly.5", case, f(g), f(g - STEP));
    }
    c.pair(
        d,
        "poly.5",
        "mvptap",
        poly_beside(MVPTAP, false, g),
        poly_beside(MVPTAP, false, 0.0),
    );

    let g = c.v("poly.9", "min_space", 0.48);
    let mrp1 = |g: f64| {
        let mut v = resistor(&[]);
        v.extend(square(NDIFF, false, 0.35 + g));
        v
    };
    c.pair(d, "poly.9", "mrp1", mrp1(g), mrp1(g - STEP));
    let xhr = |g: f64| beside_res(vec![bx("poly", 0.35 + g, 0.0, 0.15, 2.0)]);
    c.pair(d, "poly.9", "xhrpoly", xhr(g), xhr(g - STEP));

    // The resistor's rpm as magic rebuilds it is 0.2 past the poly.
    let e = c.v("rpm.6", "forbidden", 0.0) + 0.525;
    let n = |g: f64| beside_res(square(NDIFF, false, 0.35 + g));
    c.pair(d, "rpm.6", "ndiff", n(e), n(e - STEP));
    let e = c.v("rpm.9", "forbidden", 0.0) + 0.585;
    let mv = |g: f64| beside_res(square(MVNDIFF, false, 0.35 + g));
    c.pair(d, "rpm.9", "mvndiff", mv(e), mv(e - STEP));
    let e = c.v("rpm.7", "forbidden", 0.0) + 0.4;
    c.pair(d, "rpm.7", "poly", xhr(e), xhr(e - STEP));

    let s = 0.125;
    for (id, tap, diff, well, diff_steps) in [
        ("psdm.5a", PTAP, NDIFF, false, false),
        ("psdm.5b", PTAP, NDIFF, false, true),
        ("nsdm.5a", NTAP, PDIFF, true, false),
        ("nsdm.5b", NTAP, PDIFF, true, true),
    ] {
        c.v(id, "forbidden", 0.0);
        let f = |s| junction(tap, diff, well, diff_steps, s);
        c.pair(d, id, "step", f(s), f(s - STEP));
    }
    let f = |s| junction(MVPTAP, MVNDIFF, false, true, s);
    c.pair(d, "psdm.5b", "mv", f(s), f(s - STEP));
}

/// A contacted 1 µm tap at the origin, its contact's centre at (0.5, 0.5), and a
/// 1 µm square of `t` whose far side is `d` right of that centre.
fn tap_reach(
    tap: (&'static str, &[&'static str]),
    t: (&'static str, &[&'static str]),
    d: f64,
) -> Vec<Shape> {
    let mut v = at(tap, 0.0, 0.0, 1.0, 1.0);
    v.extend(licon(0.415, 0.415));
    v.extend(at(t, d - 0.5, 0.0, 1.0, 1.0));
    v
}

fn devlu(c: &Corpus<'_>) {
    let d = "devlu";
    let r = 15.0;
    c.v("LU.2", "forbidden", 0.0);
    let f = |d| tap_reach(PTAP, NDIFF, d);
    c.pair(d, "LU.2", "far", f(r), f(r + STEP));
    c.v("LU.3", "forbidden", 0.0);
    let f = |d: f64| {
        let mut v = tap_reach(NTAP, PDIFF, d);
        v.push(bx("nwell", -1.0, -1.0, d + 3.0, 3.0));
        v
    };
    c.pair(d, "LU.3", "far", f(r), f(r + STEP));
    // The reach stays in the tap's well: a p-diffusion 6 µm off in a well of its own
    // has no tap, joined to the tap's well it has.
    let wells = |joined: bool| {
        let mut v = tap_reach(NTAP, PDIFF, 6.0);
        v.push(bx("nwell", -1.0, -1.0, 3.5, 3.0));
        v.push(bx("nwell", 4.5, -1.0, 3.0, 3.0));
        if joined {
            v.push(bx("nwell", 2.5, -1.0, 2.0, 3.0));
        }
        v
    };
    c.pair(d, "LU.3", "well", wells(true), wells(false));
    c.v("LU.2.1", "forbidden", 0.0);
    let f = |d: f64| {
        let mut v = tap_reach(PTAP, NDIFF, d);
        v.push(bx("dnwell", -2.0, -2.0, d + 5.0, 5.0));
        v
    };
    c.pair(d, "LU.2.1", "dnwell", f(r), f(r + STEP));
}

/// A varactor: an `l` long gate across a `w` wide n-tap with `ov` of tap left and
/// `ovr` right of it, the poly 0.2 past the tap, in an n-well `e` past the poly's ends
/// and 1 µm past the tap's sides.
fn var_gate(l: f64, w: f64, ov: f64, ovr: f64, e: f64) -> Vec<Shape> {
    let len = ov + l + ovr;
    let mut v = typed("tap", &["nsdm"], 0.0, 0.0, len, w);
    v.push(bx("poly", ov, -0.2, l, w + 0.4));
    v.push(Rect("nwell", [-1.0, -0.2 - e, len + 1.0, w + 0.2 + e]));
    v
}

/// A `w`×`h` plate of `cap` on a metal 0.5 past it.
fn plate(metal: &'static str, cap: &'static str, w: f64, h: f64) -> Vec<Shape> {
    vec![
        bx(metal, -0.5, -0.5, w + 1.0, h + 1.0),
        bx(cap, 0.0, 0.0, w, h),
    ]
}

fn devmisc(c: &Corpus<'_>) {
    let d = "devmisc";
    for (id, metal, cap) in [("capm.7", "met3", "capm"), ("cap2m.7", "met4", "cap2m")] {
        c.v(id, "forbidden", 0.0);
        let mut bent = vec![bx(metal, -0.5, -0.5, 3.0, 3.0)];
        bent.push(super::ell(cap, 0.0, 0.0, 1.0, 2.0));
        c.pair(d, id, "ell", plate(metal, cap, 2.0, 2.0), bent);
    }
    for (id, via, metal, cap, v) in [
        // Magic's via2 (via3) is the drawn one grown by its metal enclosure, 0.04
        // (0.06), and its spacing to the MIM that much smaller.
        ("capm.8", "via2", "met3", "capm", 0.14),
        ("cap2m.8", "via3", "met4", "cap2m", 0.14),
    ] {
        let g = c.vl(
            id,
            "min_space",
            &[via, if cap == "capm" { "mimcap" } else { "mimcap2" }],
            v,
        );
        let f = |g: f64| {
            let mut s = plate(metal, cap, 2.0, 2.0);
            s.push(bx(via, 2.0 + g, 0.5, 0.2, 0.2));
            s
        };
        c.pair(d, id, "via", f(g), f(g - STEP));
    }
    // The MIM capacitor's contact under the MIM2 capacitor, then across its edge.
    let cross = |x: f64| {
        let mut s = plate("met3", "capm", 4.0, 4.0);
        s.push(bx("via3", 1.0, 1.0, 0.2, 0.2));
        s.push(bx("met4", x - 0.5, -0.5, 3.0, 5.0));
        s.push(bx("cap2m", x, 0.0, 2.0, 4.0));
        s
    };
    c.pair(d, "cap2m.8", "cross", cross(0.5), cross(1.1));

    let pd = |x: f64, w: f64| vec![bx("dnwell", x, 0.0, w, w), bx("photo", x, 0.0, w, w)];
    let w = c.v("photo.2", "min_width", 3.0);
    c.pair(d, "photo.2", "narrow", pd(0.0, w), pd(0.0, w - STEP));
    let g = c.v("photo.3", "min_space", 5.0);
    let two = |g: f64| {
        let mut v = pd(0.0, 3.0);
        v.extend(pd(3.0 + g, 3.0));
        v
    };
    c.pair(d, "photo.3", "close", two(g), two(g - STEP));
    let g = c.v("photo.4", "min_space", 5.3);
    let dn = |g: f64| {
        let mut v = pd(0.0, 3.0);
        v.push(bx("dnwell", 3.0 + g, 0.0, 3.0, 3.0));
        v
    };
    c.pair(d, "photo.4", "dnwell", dn(g), dn(g - STEP));

    let l = c.v("var.1", "min_width", 0.18);
    c.pair(
        d,
        "var.1",
        "short",
        var_gate(l, 1.0, 0.5, 0.5, 1.0),
        var_gate(l - STEP, 1.0, 0.5, 0.5, 1.0),
    );
    let w = c.v("var.2", "min_gate_length", 1.0);
    c.pair(
        d,
        "var.2",
        "narrow",
        var_gate(0.5, w, 0.5, 0.5, 1.0),
        var_gate(0.5, w - STEP, 0.5, 0.5, 1.0),
    );
    let o = c.vl("var.4", "min_enclosure", &["varPastGate", "varPeri"], 0.25);
    c.pair(
        d,
        "var.4",
        "tap",
        var_gate(0.5, 1.0, 0.5, o, 1.0),
        var_gate(0.5, 1.0, 0.5, o - STEP, 1.0),
    );
    c.v("varac.5", "forbidden", 0.0);
    c.pair(
        d,
        "varac.5",
        "well",
        var_gate(0.5, 1.0, 0.5, 0.5, 0.15),
        var_gate(0.5, 1.0, 0.5, 0.5, 0.15 - STEP),
    );
    // The high-Vt varactor too, which magic's var_poly_no_nwell leaves out.
    let hvt = |e: f64| {
        let mut v = var_gate(0.5, 1.0, 0.5, 0.5, e);
        v.push(Rect("hvtp", [-0.5, -0.5, 2.0, 1.5]));
        v
    };
    c.pair(d, "varac.5", "hvt", hvt(0.15), hvt(0.15 - STEP));
    c.v("varac.7", "forbidden", 0.0);
    let pdiff = |x: f64| {
        let mut v = var_gate(0.5, 1.0, 0.5, 0.5, 1.0);
        v.extend(at(PDIFF, x, 0.0, 0.5, 0.5));
        v
    };
    c.pair(d, "varac.7", "pdiff", pdiff(4.0), pdiff(1.8));

    let pad = |e: f64| {
        vec![
            bx("pad", 0.0, 0.0, 5.0, 5.0),
            Rect("rdl", [-e, -11.0, 16.0, 16.0]),
        ]
    };
    let e = c.v("rdl.3", "min_enclosure", 10.75);
    c.pair(d, "rdl.3", "pad", pad(e), pad(e - STEP));
    let g = c.v("rdl.6", "min_space", 19.66);
    let unrelated = |g: f64| {
        vec![
            bx("pad", 0.0, 0.0, 5.0, 5.0),
            bx("rdl", 5.0 + g, 0.0, 10.0, 10.0),
        ]
    };
    c.pair(d, "rdl.6", "rdl", unrelated(g), unrelated(g - STEP));
}

/// A tap `t` of depth `d` butted left of (`across`: below) a 1 µm square of `diff`.
fn butting(
    t: (&'static str, &[&'static str]),
    diff: (&'static str, &[&'static str]),
    well: bool,
    across: bool,
    d: f64,
) -> Vec<Shape> {
    let mut v = at(diff, 0.0, 0.0, 1.0, 1.0);
    if across {
        v.extend(at(t, 0.0, -d, 1.0, d));
    } else {
        v.extend(at(t, -d, 0.0, d, 1.0));
    }
    if well {
        v.push(bx("nwell", -2.0, -2.0, 4.0, 4.0));
    }
    v
}

/// A tap `w` wide between two 1 µm squares of `diff`.
fn sandwich(
    t: (&'static str, &[&'static str]),
    diff: (&'static str, &[&'static str]),
    well: bool,
    w: f64,
) -> Vec<Shape> {
    let mut v = at(diff, 0.0, 0.0, 1.0, 1.0);
    v.extend(at(t, 1.0, 0.0, w, 1.0));
    v.extend(at(diff, 1.0 + w, 0.0, 1.0, 1.0));
    if well {
        v.push(bx("nwell", -1.0, -1.0, 4.0 + w, 3.0));
    }
    v
}

/// An extended-drain transistor along x, `h` tall: a 0.5 µm source, the gate `l` long
/// from its end (the diffusion stopping 0.5 under it, the rest of the poly over the
/// drift region), `drift` of drift region and a 0.6 µm drain tap, areaid.en from the
/// gate on.  The poly and areaid.en run 0.3 past the diffusion, so the drift region is
/// `h + 0.6` across.  `n`: an LDNFET, its drift and drain in the n-well; else an LDPFET,
/// its source in the n-well.
fn ed_fet(n: bool, h: f64, l: f64, drift: f64) -> Vec<Shape> {
    let imp = if n { "nsdm" } else { "psdm" };
    let end = 0.5 + l + drift + 0.6;
    let mut v = vec![
        bx("diff", 0.0, 0.0, 1.0, h),
        bx(imp, 0.0, 0.0, 1.0, h),
        bx("poly", 0.5, -0.3, l, h + 0.6),
        bx("tap", end - 0.6, 0.0, 0.6, h),
        bx(imp, end - 0.6, 0.0, 0.6, h),
        bx("hvi", -0.5, -1.0, end + 1.0, h + 2.0),
        Rect("areaid.en", [0.5, -0.3, end, h + 0.3]),
    ];
    if n {
        v.push(Rect("nwell", [0.9, -1.0, end + 1.0, h + 1.0]));
    } else {
        v.push(Rect("nwell", [-1.0, -1.0, 0.9, h + 1.0]));
    }
    v
}

fn devdir(c: &Corpus<'_>) {
    let d = "devdir";
    c.v("difftap.4", "forbidden", 0.0);
    let l = 0.29;
    for (case, t, diff, well, across) in [
        ("ptap", PTAP, NDIFF, false, false),
        ("ptap_y", PTAP, NDIFF, false, true),
        ("ntap", NTAP, PDIFF, true, false),
    ] {
        let f = |d| butting(t, diff, well, across, d);
        c.pair(d, "difftap.4", case, f(l), f(l - STEP));
    }
    c.v("difftap.16", "forbidden", 0.0);
    let f = |d| butting(MVPTAP, MVNDIFF, false, false, d);
    c.pair(d, "difftap.16", "mvptap", f(0.7), f(0.7 - STEP));

    let w = c.v("difftap.5", "min_space", 0.4);
    let f = |w| sandwich(NTAP, PDIFF, true, w);
    c.pair(d, "difftap.5", "ntap", f(w), f(w - STEP));
    let f = |w| sandwich(PTAP, NDIFF, false, w);
    c.pair(d, "difftap.5", "ptap", f(w), f(w - STEP));

    let g = c.v("poly.6", "min_space", 0.3);
    for (case, kind, tap) in [("nfet", K_N, PTAP), ("pfet", K_P, NTAP)] {
        let f = |g: f64| {
            let mut v = Fet {
                sl: g,
                ..Fet::lv(kind)
            }
            .draw();
            v.extend(at(tap, -0.5, 0.0, 0.5, 0.42));
            v
        };
        c.pair(d, "poly.6", case, f(g), f(g - STEP));
    }
    // A p-tap off the diffusion, 0.11 right of the gate's corner and 0.27 above it, as
    // the crow flies short of the value: no butting edge, no rule.
    let mut apart = Fet::lv(K_N).draw();
    apart.extend(at(PTAP, 0.76, 0.69, 0.5, 0.42));
    let mut butted = Fet {
        sl: g - STEP,
        ..Fet::lv(K_N)
    }
    .draw();
    butted.extend(at(PTAP, -0.5, 0.0, 0.5, 0.42));
    c.pair(d, "poly.6", "apart", apart, butted);

    let g = c.v("lvtn.3b", "min_space", 0.415);
    let f = |g| two_gates("nsdm", "lvtn", None, false, g);
    c.pair(d, "lvtn.3b", "nfet", f(g), f(g - STEP));

    // An MV varactor: the n-well 0.76 past the gate above, 0.2 + e below, 1.5 along it.
    let e = c.v("lvtn.10", "min_enclosure", 0.56);
    let mvvar = |e: f64| {
        let mut v = typed("tap", &["nsdm", "hvi"], 0.0, 0.0, 1.5, 1.0);
        v.push(bx("poly", 0.5, -0.2, 0.5, 1.4));
        v.push(Rect("nwell", [-1.0, -e, 2.5, 1.76]));
        v
    };
    c.pair(d, "lvtn.10", "mvvar", mvvar(e), mvvar(e - STEP));

    let h = 5.0;
    let l = c.v("denmos.1", "min_space", 1.055);
    let f = |l| ed_fet(true, h, l, 3.0);
    c.pair(d, "denmos.1", "length", f(l), f(l - STEP));
    let l = c.v("depmos.1", "min_space", 1.05);
    let f = |l| ed_fet(false, h, l, 3.0);
    c.pair(d, "depmos.1", "length", f(l), f(l - STEP));
    let s = c.v("denmos.6", "min_space", 2.51);
    let f = |s: f64| ed_fet(true, h, 1.1, s - 1.1);
    c.pair(d, "denmos.6", "drain", f(s), f(s - STEP));
    let s = c.v("depmos.6", "min_space", 2.11);
    let f = |s: f64| ed_fet(false, h, 1.1, s - 1.1);
    c.pair(d, "depmos.6", "drain", f(s), f(s - STEP));
    // The drift region across: the device 0.6 shorter, as poly and areaid.en run past.
    let w = c.v("denmos.2", "min_gate_length", 5.0);
    for (case, n) in [("n", true), ("p", false)] {
        let f = |w: f64| ed_fet(n, w - 0.6, 1.1, 3.0);
        c.pair(d, "denmos.2", case, f(w), f(w - STEP));
    }
}

/// A 4 µm plate of `m` with two 0.3 µm fingers out of its top, `g` apart.
fn fingers(m: &'static str, g: f64) -> Vec<Shape> {
    vec![
        bx(m, 0.0, 0.0, 4.0, 4.0),
        bx(m, 1.0, 4.0, 0.3, 1.0),
        bx(m, 1.3 + g, 4.0, 0.3, 1.0),
    ]
}

fn devmet(c: &Corpus<'_>) {
    let d = "devmet";
    for (rule, m, v) in [
        ("met1.3a", "met1", 0.28),
        ("met2.3a", "met2", 0.28),
        ("met3.3c", "met3", 0.4),
        ("met4.5a", "met4", 0.4),
    ] {
        let g = c.v(rule, "min_space", v);
        c.pair(d, rule, "fingers", fingers(m, g), fingers(m, g - STEP));
    }
}
