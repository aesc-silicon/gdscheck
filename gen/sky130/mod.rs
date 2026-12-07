// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Generated SKY130 rule patterns, in µm on the 5 nm manufacturing grid.
//!
//! Each rule gets a good and a bad layout under `tests/data/sky130A/generated/<deck>/`:
//! the good one drawn exactly at the limit, the bad one a grid step past it. Expectations
//! live in `tests/sky130A.rs`. The limits are the KLayout deck's
//! (`libs.tech/klayout/drc/sky130A_mr.drc` and `met_min_ca_density.lydrc`); the
//! generator checks the decks against them.

mod antenna;
mod beol;
mod devangle;
mod device;
mod feol;
mod offgrid;

use crate::helpers::{layer, library, rect, write_gz};
use gds21::GdsElement;
use gdscheck::pdk::{PdkConfig, RuleDefinition};

const DIR: &str = "tests/data/sky130A/generated";
/// The manufacturing grid: one step past a limit.
const STEP: f64 = 0.005;

/// A drawn shape: a rectangle `[x0, y0, x1, y1]` µm, or a polygon.
enum Shape {
    Rect(&'static str, [f64; 4]),
    Poly(&'static str, Vec<(f64, f64)>),
}

use Shape::{Poly, Rect};

/// A `w`×`h` rectangle with its lower-left corner at (x, y).
fn bx(l: &'static str, x: f64, y: f64, w: f64, h: f64) -> Shape {
    Rect(l, [x, y, x + w, y + h])
}

/// A square ring `size` across with walls `w` thick, lower-left at (x, y), as four
/// rectangles the merge joins into one region with a hole.
fn ring(l: &'static str, x: f64, y: f64, size: f64, w: f64) -> Vec<Shape> {
    vec![
        bx(l, x, y, size, w),
        bx(l, x, y + size - w, size, w),
        bx(l, x, y, w, size),
        bx(l, x + size - w, y, w, size),
    ]
}

/// A frame over [x0, x1] × [y0, y1] with walls `w` thick, as four rectangles.
fn frame(l: &'static str, x0: f64, y0: f64, x1: f64, y1: f64, w: f64) -> Vec<Shape> {
    vec![
        Rect(l, [x0, y0, x1, y0 + w]),
        Rect(l, [x0, y1 - w, x1, y1]),
        Rect(l, [x0, y0, x0 + w, y1]),
        Rect(l, [x1 - w, y0, x1, y1]),
    ]
}

/// An L: a `w`-wide arm along x and one along y, each `arm` long.
fn ell(l: &'static str, x: f64, y: f64, w: f64, arm: f64) -> Shape {
    Poly(
        l,
        vec![
            (x, y),
            (x + arm, y),
            (x + arm, y + w),
            (x + w, y + w),
            (x + w, y + arm),
            (x, y + arm),
        ],
    )
}

struct Corpus<'a> {
    pdk: &'a PdkConfig,
    rules: Vec<RuleDefinition>,
}

impl Corpus<'_> {
    /// The runset's `v` for rule `id`, after checking every `check` entry of it in the
    /// decks says the same.
    fn v(&self, id: &str, check: &str, v: f64) -> f64 {
        self.agree(id, check, "value", v, |r| Some(r.value))
    }

    /// As [`Self::v`], for the entries of `id` on `layers` only: a rule with a value per
    /// device type.
    fn vl(&self, id: &str, check: &str, layers: &[&str], v: f64) -> f64 {
        let found: Vec<_> = self
            .rules
            .iter()
            .filter(|r| r.id == id && r.check == check)
            .filter(|r| {
                r.layers
                    .iter()
                    .map(|l| l.name.as_str())
                    .eq(layers.iter().copied())
            })
            .collect();
        assert!(!found.is_empty(), "{id} has no {check} entry on {layers:?}");
        for r in found {
            assert!(
                (r.value - v).abs() < 1e-9,
                "{id} {check} on {layers:?}: deck value is {}, the runset says {v}",
                r.value
            );
        }
        v
    }

    fn agree(
        &self,
        id: &str,
        check: &str,
        what: &str,
        v: f64,
        read: impl Fn(&RuleDefinition) -> Option<f64>,
    ) -> f64 {
        let found: Vec<_> = self
            .rules
            .iter()
            .filter(|r| r.id == id && r.check == check)
            .collect();
        assert!(!found.is_empty(), "{id} has no {check} entry in any deck");
        for r in found {
            let got = read(r).unwrap_or_else(|| panic!("{id} {check} has no numeric {what}"));
            assert!(
                (got - v).abs() < 1e-9,
                "{id} {check}: deck {what} is {got}, the runset says {v}"
            );
        }
        v
    }

    fn element(&self, s: &Shape) -> GdsElement {
        match s {
            Rect(l, [x0, y0, x1, y1]) => rect(layer(self.pdk, l), *x0, *y0, *x1, *y1),
            Poly(l, pts) => crate::helpers::poly(layer(self.pdk, l), pts),
        }
    }

    /// Write `<deck>/<rule>.<case>.good.gds.gz` and `.bad.gds.gz`.
    fn pair(&self, deck: &str, rule: &str, case: &str, good: Vec<Shape>, bad: Vec<Shape>) {
        for (polarity, shapes) in [("good", good), ("bad", bad)] {
            self.write(deck, &format!("{rule}.{case}.{polarity}"), shapes);
        }
    }

    /// [`Self::pair`], each layout drawn in a cell `cell` that TOP places at the origin.
    fn pair_in(
        &self,
        deck: &str,
        rule: &str,
        case: &str,
        cell: &str,
        good: Vec<Shape>,
        bad: Vec<Shape>,
    ) {
        for (polarity, shapes) in [("good", good), ("bad", bad)] {
            let elems = shapes.iter().map(|s| self.element(s)).collect();
            let mut lib = library(cell, elems);
            let mut top = gds21::GdsStruct::new("TOP");
            top.elems
                .push(GdsElement::GdsStructRef(gds21::GdsStructRef {
                    name: cell.into(),
                    xy: gds21::GdsPoint::new(0, 0),
                    ..Default::default()
                }));
            lib.structs.push(top);
            lib.set_all_dates(gds21::GdsDateTime::from(&[0i16, 1, 1, 0, 0, 0]));
            let dir = format!("{DIR}/{deck}");
            std::fs::create_dir_all(&dir).expect("pattern directory");
            write_gz(&format!("{dir}/{rule}.{case}.{polarity}.gds.gz"), lib);
        }
    }

    fn write(&self, deck: &str, name: &str, shapes: Vec<Shape>) {
        let elems = shapes.iter().map(|s| self.element(s)).collect();
        let dir = format!("{DIR}/{deck}");
        std::fs::create_dir_all(&dir).expect("pattern directory");
        write_gz(&format!("{dir}/{name}.gds.gz"), library("TOP", elems));
    }
}

pub fn generate(pdk: &PdkConfig) {
    let rules = pdk
        .decks
        .iter()
        .flat_map(|d| {
            pdk.load_deck(&d.name)
                .unwrap_or_else(|e| panic!("failed to load deck '{}': {e}", d.name))
        })
        .collect();
    let c = Corpus { pdk, rules };
    beol::generate(&c);
    feol::generate(&c);
    offgrid::generate(&c);
    device::generate(&c);
    antenna::generate(&c);
    devangle::generate(&c);
}
