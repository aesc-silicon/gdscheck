// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! SKY130 (variant A) rule and suite regression tests.

use gdscheck::run_drc;
use rstest::rstest;
use std::collections::{BTreeMap, BTreeSet};

const PDK: &str = "sky130A";

fn ids(pdk: &gdscheck::pdk::PdkConfig, suite: &str) -> BTreeSet<String> {
    pdk.load_suite(suite)
        .expect("suite loads")
        .iter()
        .map(|r| format!("{} {} {}", r.id, r.check, r.value))
        .collect()
}

#[test]
fn main_is_beol_and_density() {
    let pdk = gdscheck::pdk::PdkConfig::for_process(PDK).expect("PDK loads");
    let (beol, density) = (ids(&pdk, "beol"), ids(&pdk, "density"));
    assert!(
        beol.is_disjoint(&density),
        "a rule in both beol and density"
    );
    let both: BTreeSet<String> = beol.union(&density).cloned().collect();
    assert_eq!(ids(&pdk, "main"), both);
    assert!(ids(&pdk, "floating").is_disjoint(&ids(&pdk, "main")));
}

/// Every rule in every deck has a generated fixture, and every fixture names a rule
/// its deck still has. A fixture is `<rule>.<case>.<good|bad>.gds.gz`.
#[test]
fn every_rule_has_a_generated_fixture() {
    let pdk = gdscheck::pdk::PdkConfig::for_process(PDK).unwrap();
    for deck in &pdk.decks {
        let ids: BTreeSet<String> = pdk
            .load_deck(&deck.name)
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        let dir = format!("tests/data/sky130A/generated/{}", deck.name);
        let mut drawn = BTreeSet::new();
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir}: {e}")) {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let stem = name
                .strip_suffix(".gds.gz")
                .unwrap_or_else(|| panic!("{dir}/{name} is not a fixture"));
            let rule = stem.rsplitn(3, '.').last().unwrap();
            assert!(
                ids.contains(rule),
                "{dir}/{name}: {} has no rule {rule}",
                deck.name
            );
            drawn.insert(rule.to_string());
        }
        let missing: Vec<&String> = ids.difference(&drawn).collect();
        assert!(
            missing.is_empty(),
            "{}: no fixture for {missing:?}",
            deck.name
        );
    }
}

/// The good layout, drawn at the limit, is silent; the bad one, a grid step past it,
/// reports only its rule, `count` times, besides the rules in `ignore`.
fn pattern(deck: &str, rule: &str, case: &str, count: usize, ignore: &[&str]) {
    for (polarity, want) in [("good", 0), ("bad", count)] {
        let path = format!("tests/data/sky130A/generated/{deck}/{rule}.{case}.{polarity}.gds.gz");
        let mut got = BTreeMap::new();
        for v in run_drc(&path, PDK, &[deck], None, "TOP", false).expect("DRC run failed") {
            if !ignore.contains(&v.rule_id.as_str()) {
                *got.entry(v.rule_id).or_insert(0usize) += 1;
            }
        }
        let expected = if want == 0 {
            BTreeMap::new()
        } else {
            BTreeMap::from([(rule.to_string(), want)])
        };
        assert_eq!(got, expected, "{path}");
    }
}

/// The MIM on met4.
#[rstest]
#[case("cap2m.11", "met4", 1)]
#[case("cap2m.1", "narrow", 2)]
#[case("cap2m.2a", "close", 1)]
#[case("cap2m.2b", "plates", 1)]
#[case("cap2m.3_a", "short", 1)]
#[case("cap2m.4", "short", 1)]
#[case("cap2m.5", "close", 1)]
fn cap2m(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("cap2m", rule, case, count, &[]);
}

/// The MIM on met3. A met3 within 0.5 µm of a capm is within 1.2 µm of its bottom
/// plate, so capm.11 always brings capm.2b_a.
#[rstest]
#[case("capm.11", "met3", 1)]
#[case("capm.1", "narrow", 2)]
#[case("capm.2a", "close", 1)]
#[case("capm.2b_a", "met3", 1)]
#[case("capm.2b", "plates", 1)]
#[case("capm.3", "short", 1)]
#[case("capm.4", "short", 1)]
#[case("capm.5", "close", 1)]
fn capm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "capm.11" => &["capm.2b_a"],
        _ => &[],
    };
    pattern("capm", rule, case, count, ignore);
}

/// Each metal at its density limit over the boundary, drawing and fill together.
#[rstest]
#[case("li1.pd.1d", "dense", 1)]
#[case("m1.pd.1d", "dense", 1)]
#[case("m2.pd.1d", "dense", 1)]
#[case("m3.pd.1d", "dense", 1)]
#[case("m4.pd.1d", "dense", 1)]
#[case("m5.pd.1d", "dense", 1)]
fn density(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("density", rule, case, count, &[]);
}

/// A metal touching no via.
#[rstest]
#[case("m1.x", "alone", 1)]
#[case("m2.x", "alone", 1)]
#[case("m3.x", "alone", 1)]
#[case("m4.x", "alone", 1)]
#[case("m5.x", "alone", 1)]
fn floating(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("floating", rule, case, count, &[]);
}

/// Local interconnect, outside and inside the core marker, and its resistor.
#[rstest]
#[case("li.1", "narrow", 2)]
#[case("li.3", "close", 1)]
#[case("li.5", "opposite", 1)]
#[case("li.6", "small", 1)]
#[case("li.7", "close", 1)]
#[case("li.8", "narrow", 2)]
#[case("MR_li.WID.4", "narrow", 2)]
fn li1(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("li1", rule, case, count, &[]);
}

/// The contact: a bent one also breaks its maximum length; a seal-ring one has its own
/// width, maximum width and marker.
#[rstest]
#[case("ct.1_a", "narrow", 2)]
#[case("ct.1_b", "long", 1)]
#[case("ct.1", "ell", 1)]
#[case("ct.2", "close", 1)]
#[case("ct.3_a", "ring", 1)]
#[case("ct.3_b", "ring", 1)]
#[case("ct.3", "ring", 8)]
#[case("ct.4", "uncovered", 1)]
fn mcon(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "ct.1" => &["ct.1_b"],
        _ => &[],
    };
    pattern("mcon", rule, case, count, ignore);
}

/// Width, space, the space to metal wider than 3 µm (an opening by 1.5 µm, KLayout's
/// own construction: a plate exactly 3 µm across is not wide, its corner and a wall cut
/// by an attached wire are), the mcon enclosures and cover, area and hole area.
#[rstest]
#[case("791_m1.4", "short", 1)]
#[case("m1.1", "narrow", 2)]
#[case("m1.2", "close", 1)]
#[case("m1.3ab", "corner", 1)]
#[case("m1.3ab", "tail", 1)]
#[case("m1.3ab", "three", 1)]
#[case("m1.3ab", "wide", 1)]
#[case("m1.4", "uncovered", 1)]
#[case("m1.5", "opposite", 1)]
#[case("m1.6", "small", 1)]
#[case("m1.7", "hole", 1)]
fn met1(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("met1", rule, case, count, &[]);
}

/// As met1, with the via's enclosures, the core one among them.
#[rstest]
#[case("m2.1", "narrow", 2)]
#[case("m2.2", "close", 1)]
#[case("m2.3ab", "corner", 1)]
#[case("m2.3ab", "tail", 1)]
#[case("m2.3ab", "three", 1)]
#[case("m2.3ab", "wide", 1)]
#[case("m2.4_a", "uncovered", 1)]
#[case("m2.4_b", "core", 1)]
#[case("m2.4", "short", 1)]
#[case("m2.5", "opposite", 1)]
#[case("m2.6", "small", 1)]
#[case("m2.7", "hole", 1)]
fn met2(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("met2", rule, case, count, &[]);
}

/// As met1, with via2's enclosure.
#[rstest]
#[case("m3.1", "narrow", 2)]
#[case("m3.2", "close", 1)]
#[case("m3.3cd", "corner", 1)]
#[case("m3.3cd", "tail", 1)]
#[case("m3.3cd", "three", 1)]
#[case("m3.3cd", "wide", 1)]
#[case("m3.4_a", "uncovered", 1)]
#[case("m3.4", "short", 1)]
#[case("m3.6", "small", 1)]
#[case("m3.7", "hole", 1)]
fn met3(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("met3", rule, case, count, &[]);
}

/// As met1, with via3's enclosure.
#[rstest]
#[case("m4.1", "narrow", 2)]
#[case("m4.2", "close", 1)]
#[case("m4.3_a", "uncovered", 1)]
#[case("m4.3", "short", 1)]
#[case("m4.4a", "small", 1)]
#[case("m4.5ab", "corner", 1)]
#[case("m4.5ab", "tail", 1)]
#[case("m4.5ab", "three", 1)]
#[case("m4.5ab", "wide", 1)]
#[case("m4.7", "hole", 1)]
fn met4(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("met4", rule, case, count, &[]);
}

/// As met1; a hole narrower than met5's 1.6 µm space is a notch as well, whatever its
/// area.
#[rstest]
#[case("m5.1", "narrow", 2)]
#[case("m5.2", "close", 1)]
#[case("m5.3_a", "uncovered", 1)]
#[case("m5.3", "short", 1)]
#[case("m5.4", "small", 1)]
#[case("m5.7", "hole", 1)]
fn met5(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "m5.7" => &["m5.2"],
        _ => &[],
    };
    pattern("met5", rule, case, count, ignore);
}

/// The pad space and the module-cut marker.
#[rstest]
#[case("moduleCut.1", "marker", 1)]
#[case("pad.2", "close", 1)]
fn pad(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("pad", rule, case, count, &[]);
}

/// The via2: a bent one also breaks its maximum length.
#[rstest]
#[case("via2.1a_a", "narrow", 2)]
#[case("via2.1a_b", "long", 1)]
#[case("via2.1a", "ell", 1)]
#[case("via2.2", "close", 1)]
#[case("via2.3_a", "ring", 1)]
#[case("via2.3_b", "ring", 1)]
#[case("via2.3", "ring", 8)]
#[case("via2.4_a", "uncovered", 1)]
#[case("via2.4", "short", 1)]
#[case("via2.5", "opposite", 1)]
fn via2(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via2.1a" => &["via2.1a_b"],
        _ => &[],
    };
    pattern("via2", rule, case, count, ignore);
}

/// The via3: a bent one also breaks its maximum length.
#[rstest]
#[case("via3.1_a", "narrow", 2)]
#[case("via3.1_b", "long", 1)]
#[case("via3.1", "ell", 1)]
#[case("via3.2", "close", 1)]
#[case("via3.4_a", "uncovered", 1)]
#[case("via3.4", "short", 1)]
#[case("via3.5", "opposite", 1)]
fn via3(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via3.1" => &["via3.1_b"],
        _ => &[],
    };
    pattern("via3", rule, case, count, ignore);
}

/// The via4: a bent one also breaks its maximum length.
#[rstest]
#[case("via4.1_a", "narrow", 2)]
#[case("via4.1_b", "long", 1)]
#[case("via4.1", "ell", 1)]
#[case("via4.2", "close", 1)]
#[case("via4.3_a", "ring", 1)]
#[case("via4.3_b", "ring", 1)]
#[case("via4.3", "ring", 8)]
#[case("via4.4_a", "uncovered", 1)]
#[case("via4.4", "short", 1)]
fn via4(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via4.1" => &["via4.1_b"],
        _ => &[],
    };
    pattern("via4", rule, case, count, ignore);
}

/// The via: a bent one also breaks its maximum length.
#[rstest]
#[case("via.1a_a", "narrow", 2)]
#[case("via.1a_b", "long", 1)]
#[case("via.1a", "ell", 1)]
#[case("via.2", "close", 1)]
#[case("via.3_a", "ring", 1)]
#[case("via.3_b", "ring", 1)]
#[case("via.3", "ring", 8)]
#[case("via.4a_a", "uncovered", 1)]
#[case("via.4a", "short", 1)]
#[case("via.5a", "opposite", 1)]
fn via(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via.1a" => &["via.1a_b"],
        _ => &[],
    };
    pattern("via", rule, case, count, ignore);
}
