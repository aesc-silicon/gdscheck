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
        .map(|r| format!("{} {} {} {:?}", r.id, r.check, r.value, r.layers))
        .collect()
}

#[test]
fn main_is_feol_beol_density_device_and_antenna() {
    let pdk = gdscheck::pdk::PdkConfig::for_process(PDK).expect("PDK loads");
    let parts = ["feol", "beol", "density", "device", "antenna"].map(|s| ids(&pdk, s));
    let mut all = BTreeSet::new();
    for part in &parts {
        assert!(
            all.is_disjoint(part),
            "a rule in two of feol, beol, density, device and antenna"
        );
        all.extend(part.iter().cloned());
    }
    assert_eq!(ids(&pdk, "main"), all);
    assert!(ids(&pdk, "floating").is_disjoint(&ids(&pdk, "main")));
    assert!(ids(&pdk, "offgrid").is_disjoint(&ids(&pdk, "main")));
    assert!(ids(&pdk, "zeroarea").is_disjoint(&ids(&pdk, "main")));
    let mut core = ids(&pdk, "main");
    core.retain(|r| !parts[2].contains(r) && !parts[4].contains(r));
    assert_eq!(
        ids(&pdk, "core"),
        core,
        "core is main but density and antenna"
    );
    let precheck: BTreeSet<String> = parts[0].union(&parts[1]).cloned().collect();
    assert_eq!(ids(&pdk, "precheck"), precheck, "precheck is feol and beol");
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
/// reports only its rule, `count` times, besides the rules in `ignore` and what a PDK
/// waiver covers.
fn pattern(deck: &str, rule: &str, case: &str, count: usize, ignore: &[&str]) {
    for (polarity, want) in [("good", 0), ("bad", count)] {
        let path = format!("tests/data/sky130A/generated/{deck}/{rule}.{case}.{polarity}.gds.gz");
        let mut got = BTreeMap::new();
        for v in
            run_drc(&path, PDK, &[deck], None, "TOP", deck == "antenna").expect("DRC run failed")
        {
            if v.waived.is_none() && !ignore.contains(&v.rule_id.as_str()) {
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
#[case("cap2m.1", "narrow", 2)]
#[case("cap2m.11", "met4", 1)]
#[case("cap2m.2a", "close", 1)]
#[case("cap2m.2b", "plates", 1)]
#[case("cap2m.3_a", "short", 1)]
#[case("cap2m.4", "short", 1)]
#[case("cap2m.5", "abut", 1)]
#[case("cap2m.5", "close", 1)]
fn cap2m(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("cap2m", rule, case, count, &[]);
}

/// The MIM on met3. A met3 within 0.5 µm of a capm is within 1.2 µm of its bottom
/// plate, so capm.11 always brings capm.2b_a.
#[rstest]
#[case("capm.1", "narrow", 2)]
#[case("capm.11", "met3", 1)]
#[case("capm.2a", "close", 1)]
#[case("capm.2b", "plates", 1)]
#[case("capm.2b_a", "met3", 1)]
#[case("capm.3", "short", 1)]
#[case("capm.4", "short", 1)]
#[case("capm.5", "abut", 1)]
#[case("capm.5", "close", 1)]
fn capm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "capm.11" => &["capm.2b_a"],
        _ => &[],
    };
    pattern("capm", rule, case, count, ignore);
}

/// Each metal at its density limit over the boundary, drawing and fill together, and
/// with every other datatype the deck reads.
#[rstest]
#[case("li1.pd.1d", "dense", 1)]
#[case("m1.pd.1d", "dense", 1)]
#[case("m2.pd.1d", "dense", 1)]
#[case("m3.pd.1d", "dense", 1)]
#[case("m4.pd.1d", "dense", 1)]
#[case("m5.pd.1d", "dense", 1)]
#[case("li1.pd.1d", "datatypes", 1)]
#[case("m1.pd.1d", "datatypes", 1)]
#[case("m2.pd.1d", "datatypes", 1)]
#[case("m3.pd.1d", "datatypes", 1)]
#[case("m4.pd.1d", "datatypes", 1)]
#[case("m5.pd.1d", "datatypes", 1)]
fn density(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("density", rule, case, count, &[]);
}

/// Diffusion and tap, outside, inside and across the core marker, whose own edge
/// KLayout reads as outside it. A narrow tap across the marker is narrow outside it as
/// well, so difftap.1_b brings difftap.1_c.
#[rstest]
#[case("difftap.1", "across", 2)]
#[case("difftap.1", "edge", 2)]
#[case("difftap.1_a", "narrow", 2)]
#[case("difftap.1_b", "across", 2)]
#[case("difftap.1_b", "edge", 2)]
#[case("difftap.1_c", "narrow", 2)]
#[case("difftap.2", "core", 2)]
#[case("difftap.3", "close", 1)]
fn difftap(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "difftap.1_b" => &["difftap.1_c"],
        _ => &[],
    };
    pattern("difftap", rule, case, count, ignore);
}

/// Diffusion and tap by device type. A tap in a well is difftap.11 or .18 besides, and
/// LV p-diffusion in an MV well difftap.18 and .21.
#[rstest]
#[case("difftap.3", "lvmv", 1)]
#[case("difftap.3", "nfet", 1)]
#[case("difftap.3", "pfet", 1)]
#[case("difftap.8", "well", 1)]
#[case("difftap.9", "incore", 1)]
#[case("difftap.9", "well", 1)]
#[case("difftap.10", "well", 1)]
#[case("difftap.11", "inside", 1)]
#[case("difftap.11", "well", 1)]
#[case("difftap.14", "narrow", 2)]
#[case("difftap.15a", "close", 1)]
#[case("difftap.15b", "close", 1)]
#[case("difftap.17", "well", 1)]
#[case("difftap.18", "inside", 1)]
#[case("difftap.18", "lvndiff", 1)]
#[case("difftap.19", "well", 1)]
#[case("difftap.20", "inside", 1)]
#[case("difftap.21", "lvpdiff", 1)]
#[case("difftap.22", "n", 1)]
#[case("difftap.22", "p", 1)]
#[case("difftap.24", "well", 1)]
#[case("nsdm.10b", "small", 1)]
#[case("psdm.10b", "small", 1)]
fn devdiff(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match (rule, case) {
        ("difftap.18", "inside") => &["difftap.21"],
        ("difftap.20", _) => &["difftap.11", "difftap.18"],
        ("difftap.21", _) | ("difftap.22", "p") => &["difftap.18", "difftap.21"],
        _ => &[],
    };
    let ignore: Vec<&str> = ignore.iter().copied().filter(|r| *r != rule).collect();
    pattern("devdiff", rule, case, count, &ignore);
}

/// Gates by device type: magic's lists, a value per type where it has one.
#[rstest]
#[case("difftap.2", "sc", 2)]
#[case("difftap.2", "sonos", 2)]
#[case("difftap.2", "std", 2)]
#[case("licon.10", "mvvar", 1)]
#[case("licon.10", "var", 1)]
#[case("licon.11", "hvt", 1)]
#[case("licon.11", "incore", 1)]
#[case("licon.11", "lv", 1)]
#[case("licon.11", "mv", 1)]
#[case("licon.11", "sc", 1)]
#[case("licon.11", "sonos", 1)]
#[case("licon.14", "incore", 1)]
#[case("licon.14", "ndiff", 1)]
#[case("licon.9", "pdiff", 1)]
#[case("poly.11", "step", 2)]
#[case("poly.13", "mvn", 2)]
#[case("poly.13", "mvp", 2)]
#[case("poly.13", "mvvar", 2)]
#[case("poly.1b", "short", 2)]
#[case("poly.7", "incore", 1)]
#[case("poly.7", "mvn", 1)]
#[case("poly.7", "mvp", 1)]
#[case("poly.7", "n", 1)]
#[case("poly.7", "p", 1)]
#[case("poly.8", "sc", 2)]
#[case("poly.8", "sonos", 2)]
#[case("poly.8", "std", 2)]
fn devgate(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devgate", rule, case, count, &[]);
}

/// Magic's rules on the SRAM core's transistors, which the device decks leave alone.
#[rstest]
#[case("difftap.2", "core", 2)]
#[case("difftap.2", "ppu", 2)]
#[case("licon.11", "core", 1)]
#[case("licon.11", "ppu", 1)]
#[case("poly.8", "core", 2)]
fn devcore(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devcore", rule, case, count, &[]);
}

/// The device rules on diffusion, tap, poly and their contacts leave the SRAM core
/// (areaid.ce) to rules of its own: every layout one of them reports is silent once
/// the core marker covers it. The `incore` patterns draw that for the rules the PDK's
/// OpenRAM bit cells break; this covers each bad pattern of those decks.
#[test]
fn device_rules_leave_the_sram_core() {
    use gds21::{GdsBoundary, GdsElement, GdsPoint};
    let pdk = gdscheck::pdk::PdkConfig::for_process(PDK).unwrap();
    let ce = pdk.layer("areaid.ce").expect("areaid.ce");
    // The decks whose every rule reads off the core, and the rules that do in the
    // decks that also hold rules on wells, metal and markers.
    let decks: [(&str, &[&str]); 8] = [
        ("devdiff", &[]),
        ("devgate", &[]),
        ("devlicon", &[]),
        ("devpoly", &[]),
        ("devlu", &[]),
        ("devdir", &[]),
        (
            "devwell",
            &[
                "dnwell.5", "hvtp.4", "lvtn.3a", "lvtn.9", "tunm.6a", "tunm.8",
            ],
        ),
        (
            "devmisc",
            &["var.1", "var.2", "var.4", "varac.5", "varac.7"],
        ),
    ];
    let mut covered = 0;
    for (deck, only) in decks {
        let dir = format!("tests/data/sky130A/generated/{deck}");
        for entry in std::fs::read_dir(&dir).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            let Some(stem) = name.strip_suffix(".bad.gds.gz") else {
                continue;
            };
            let rule = stem.rsplit_once('.').unwrap().0;
            if !only.is_empty() && !only.contains(&rule) {
                continue;
            }
            let path = format!("{dir}/{name}");
            let mut lib = gdscheck::load_gds(&path).unwrap();
            let rules = |lib: &gds21::GdsLibrary| -> BTreeSet<String> {
                gdscheck::run_drc_with(lib, PDK, &[deck], None, "TOP", false)
                    .expect("DRC run failed")
                    .into_iter()
                    .filter(|v| v.waived.is_none())
                    .map(|v| v.rule_id)
                    .collect()
            };
            assert!(rules(&lib).contains(rule), "{path}: not a bad pattern");
            // The marker over everything drawn, any marker already there included.
            let top = lib.structs.iter_mut().find(|s| s.name == "TOP").unwrap();
            let far = 1_000_000;
            top.elems.push(GdsElement::GdsBoundary(GdsBoundary {
                layer: ce.gds_layer as i16,
                datatype: ce.gds_datatype as i16,
                xy: GdsPoint::vec(&[
                    (-far, -far),
                    (far, -far),
                    (far, far),
                    (-far, far),
                    (-far, -far),
                ]),
                ..Default::default()
            }));
            assert_eq!(rules(&lib), BTreeSet::new(), "{path} under areaid.ce");
            covered += 1;
        }
    }
    assert!(covered > 100, "only {covered} patterns covered");
}

/// Wells and threshold implants by device type.
#[rstest]
#[case("dnwell.5", "pdiff", 1)]
#[case("hvi.5", "lvnwell", 1)]
#[case("hvtp.4", "pfet", 1)]
#[case("lvtn.3a", "nfet", 1)]
#[case("lvtn.9", "hvtp", 1)]
#[case("nwell.4", "tap", 1)]
#[case("nwell.5a", "ring", 1)]
#[case("nwell.7", "dnwell", 1)]
#[case("nwell.8", "lv", 1)]
#[case("nwell.8", "mv", 1)]
#[case("nwell.8", "notch", 1)]
#[case("tunm.6a", "dnwell", 1)]
#[case("tunm.8", "boundary", 1)]
fn devwell(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devwell", rule, case, count, &[]);
}

/// Contacts by device type. A precision resistor's head too narrow is short on both
/// sides.
#[rstest]
#[case("licon.16", "ntap", 1)]
#[case("licon.16", "ptap", 1)]
#[case("licon.1b", "narrow", 2)]
#[case("licon.1c", "short", 1)]
#[case("licon.2", "butted", 1)]
#[case("licon.5a", "atcore", 1)]
#[case("licon.5a", "incore", 1)]
#[case("licon.5a", "mvn", 1)]
#[case("licon.5a", "mvp", 1)]
#[case("licon.5a", "n", 1)]
#[case("licon.5a", "p", 1)]
#[case("licon.5b", "ntap", 1)]
#[case("licon.5b", "ptap", 1)]
#[case("licon.5c", "n", 1)]
#[case("licon.5c", "p", 1)]
#[case("licon.7", "ntap", 1)]
#[case("licon.7", "ptap", 1)]
#[case("licon.8", "incore", 1)]
#[case("licon.8", "pad", 1)]
#[case("licon.8a", "pad", 1)]
#[case("licon.15", "npc", 1)]
fn devlicon(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devlicon", rule, case, count, &[]);
}

/// Poly beside diffusion, the poly resistors and butted junctions. Poly 0.4 from a
/// precision resistor is within poly.9's 0.48 too.
#[rstest]
#[case("nsdm.5a", "step", 1)]
#[case("nsdm.5b", "step", 1)]
#[case("poly.4", "corner", 1)]
#[case("poly.4", "incore", 1)]
#[case("poly.4", "side", 1)]
#[case("poly.5", "mvptap", 1)]
#[case("poly.5", "ntap", 1)]
#[case("poly.5", "ptap", 1)]
#[case("poly.9", "mrp1", 1)]
#[case("poly.9", "xhrpoly", 1)]
#[case("psdm.5a", "step", 1)]
#[case("psdm.5b", "mv", 1)]
#[case("psdm.5b", "step", 1)]
#[case("rpm.6", "ndiff", 1)]
#[case("rpm.7", "poly", 1)]
#[case("rpm.9", "mvndiff", 1)]
fn devpoly(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = if rule == "rpm.7" { &["poly.9"] } else { &[] };
    pattern("devpoly", rule, case, count, ignore);
}

/// Latch-up: diffusion within 15 µm of a contacted tap, the reach kept in its well.
#[rstest]
#[case("LU.2", "far", 1)]
#[case("LU.2.1", "dnwell", 1)]
#[case("LU.3", "far", 1)]
#[case("LU.3", "well", 1)]
fn devlu(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devlu", rule, case, count, &[]);
}

/// MIM capacitors, photodiodes, varactors and RDL. A narrow square photodiode is short
/// on all four sides.
#[rstest]
#[case("cap2m.7", "ell", 1)]
#[case("cap2m.8", "cross", 1)]
#[case("cap2m.8", "via", 1)]
#[case("capm.7", "ell", 1)]
#[case("capm.8", "via", 1)]
#[case("photo.2", "narrow", 4)]
#[case("photo.3", "close", 1)]
#[case("photo.4", "dnwell", 1)]
#[case("rdl.3", "pad", 1)]
#[case("rdl.6", "rdl", 1)]
#[case("var.1", "short", 2)]
#[case("var.2", "narrow", 2)]
#[case("var.4", "tap", 1)]
#[case("varac.5", "well", 2)]
#[case("varac.5", "hvt", 2)]
#[case("varac.7", "pdiff", 1)]
fn devmisc(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devmisc", rule, case, count, &[]);
}

/// Butting taps, source/drain direction and extended drain, by device type.
#[rstest]
#[case("difftap.4", "ptap", 1)]
#[case("difftap.4", "ptap_y", 1)]
#[case("difftap.4", "ntap", 1)]
#[case("difftap.16", "mvptap", 1)]
#[case("difftap.5", "ntap", 1)]
#[case("difftap.5", "ptap", 1)]
#[case("poly.6", "nfet", 1)]
#[case("poly.6", "pfet", 1)]
#[case("poly.6", "apart", 1)]
#[case("lvtn.3b", "nfet", 1)]
#[case("lvtn.10", "mvvar", 1)]
#[case("denmos.1", "length", 1)]
#[case("depmos.1", "length", 1)]
#[case("denmos.6", "drain", 1)]
#[case("depmos.6", "drain", 1)]
#[case("denmos.2", "n", 2)]
#[case("denmos.2", "p", 2)]
fn devdir(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devdir", rule, case, count, &[]);
}

/// Metal attached to huge metal.
#[rstest]
#[case("met1.3a", "fingers", 1)]
#[case("met2.3a", "fingers", 1)]
#[case("met3.3c", "fingers", 1)]
#[case("met4.5a", "fingers", 1)]
fn devmet(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devmet", rule, case, count, &[]);
}

/// Deep n-well; its space is not checked under a 20 V marker.
#[rstest]
#[case("dnwell.1", "narrow", 2)]
#[case("dnwell.2", "close", 1)]
#[case("dnwell.2", "uhvi", 1)]
fn dnwell(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("dnwell", rule, case, count, &[]);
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

/// A met1 polygon drawn with no area.
#[rstest]
#[case("zero_area_shape", "line", 1)]
fn zeroarea(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("zeroarea", rule, case, count, &[]);
}

/// Edges off 90° on diffusion, tap, poly and li (off 45° on li in the SRAM core), and
/// off 45° on the metals.
#[rstest]
#[case("x.2", "diff", 1)]
#[case("x.2", "tap", 1)]
#[case("x.2", "poly", 1)]
#[case("x.2", "polyfill", 1)]
#[case("x.2", "li", 1)]
#[case("x.2", "licore", 1)]
#[case("x.3a", "met1", 1)]
#[case("x.3a", "met2", 1)]
#[case("x.3a", "met3", 1)]
#[case("x.3a", "met4", 1)]
#[case("x.3a", "met5", 1)]
fn devangle(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("devangle", rule, case, count, &[]);
}

/// A gate tied up a stack to met5, one layer's bar or row of cuts at its antenna ratio
/// and past it, with and without a tap on the li bar.
#[rstest]
#[case("ant.poly.1", "plain", 1)]
#[case("ant.licon.1", "plain", 1)]
#[case("ant.li.1", "plain", 1)]
#[case("ant.li.1", "diode", 1)]
#[case("ant.mcon.1", "plain", 1)]
#[case("ant.mcon.1", "diode", 1)]
#[case("ant.met1.1", "plain", 1)]
#[case("ant.met1.1", "diode", 1)]
#[case("ant.met2.1", "plain", 1)]
#[case("ant.met2.1", "diode", 1)]
#[case("ant.met3.1", "plain", 1)]
#[case("ant.met3.1", "diode", 1)]
#[case("ant.met4.1", "plain", 1)]
#[case("ant.met4.1", "diode", 1)]
#[case("ant.met5.1", "plain", 1)]
#[case("ant.met5.1", "diode", 1)]
#[case("ant.via.1", "plain", 1)]
#[case("ant.via.1", "diode", 1)]
#[case("ant.via2.1", "plain", 1)]
#[case("ant.via2.1", "diode", 1)]
#[case("ant.via3.1", "plain", 1)]
#[case("ant.via3.1", "diode", 1)]
#[case("ant.via4.1", "plain", 1)]
#[case("ant.via4.1", "diode", 1)]
fn antenna(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("antenna", rule, case, count, &[]);
}

/// The high-voltage marker in the periphery.
#[rstest]
#[case("hvi.1", "narrow", 2)]
#[case("hvi.2a", "close", 1)]
fn hvi(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("hvi", rule, case, count, &[]);
}

/// The high-voltage N tip implant in the periphery.
#[rstest]
#[case("hvntm.1", "narrow", 2)]
#[case("hvntm.2", "close", 1)]
fn hvntm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("hvntm", rule, case, count, &[]);
}

/// The high-Vt PMOS implant.
#[rstest]
#[case("hvtp.1", "narrow", 2)]
#[case("hvtp.2", "close", 1)]
fn hvtp(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("hvtp", rule, case, count, &[]);
}

/// The high-Vt resistor implant, apart from hvtp: drawn edge to edge is a space of
/// nothing.
#[rstest]
#[case("hvtr.1", "narrow", 2)]
#[case("hvtr.2", "abut", 1)]
#[case("hvtr.2", "close", 1)]
#[case("hvtr.2_a", "overlap", 1)]
fn hvtr(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("hvtr", rule, case, count, &[]);
}

/// The LDMOS n-tip implant in the core.
#[rstest]
#[case("ldntm.1", "narrow", 2)]
#[case("ldntm.2", "close", 1)]
fn ldntm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("ldntm", rule, case, count, &[]);
}

/// Local interconnect, outside and inside the core marker, and its resistor.
#[rstest]
#[case("MR_li.WID.4", "narrow", 2)]
#[case("li.1", "narrow", 2)]
#[case("li.3", "close", 1)]
#[case("li.5", "opposite", 1)]
#[case("li.5", "corner", 1)]
#[case("li.6", "small", 1)]
#[case("li.7", "close", 1)]
#[case("li.8", "narrow", 2)]
fn li1(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("li1", rule, case, count, &[]);
}

/// The licon: its size, its shape, its space, npc beside it on diffusion and around
/// it on core poly, and never on poly and diffusion at once. A bent licon has edges
/// longer than 0.17 µm, so licon.1_c brings licon.1.
#[rstest]
#[case("MR_licon.SP.1", "close", 1)]
#[case("licon.1", "size", 2)]
#[case("licon.13", "abut", 1)]
#[case("licon.13", "close", 1)]
#[case("licon.13_a", "overlap", 1)]
#[case("licon.17", "gate", 1)]
#[case("licon.1_c", "ell", 1)]
#[case("licon.6", "short", 2)]
#[case("licon.6", "uncovered", 1)]
fn licon(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "licon.1_c" => &["licon.1"],
        _ => &[],
    };
    pattern("licon", rule, case, count, ignore);
}

/// The low-Vt implant, inside or outside nwell, not across it.
#[rstest]
#[case("MR_lvtn.OVL.2", "straddle", 3)]
#[case("lvtn.1a", "narrow", 2)]
#[case("lvtn.2", "close", 1)]
fn lvtn(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("lvtn", rule, case, count, &[]);
}

/// The contact: a bent one also breaks its maximum length; a seal-ring one has its own
/// width, maximum width and marker.
#[rstest]
#[case("ct.1", "ell", 1)]
#[case("ct.1_a", "narrow", 2)]
#[case("ct.1_b", "long", 1)]
#[case("ct.2", "close", 1)]
#[case("ct.3", "ring", 8)]
#[case("ct.3_a", "ring", 1)]
#[case("ct.3_b", "ring", 1)]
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
#[case("m1.4a", "legacy", 1)]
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
#[case("m2.4", "short", 1)]
#[case("m2.4_a", "uncovered", 1)]
#[case("m2.4_b", "core", 1)]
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
#[case("m3.4", "short", 1)]
#[case("m3.4_a", "uncovered", 1)]
#[case("m3.6", "small", 1)]
#[case("m3.7", "hole", 1)]
fn met3(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("met3", rule, case, count, &[]);
}

/// As met1, with via3's enclosure.
#[rstest]
#[case("m4.1", "narrow", 2)]
#[case("m4.2", "close", 1)]
#[case("m4.3", "short", 1)]
#[case("m4.3_a", "uncovered", 1)]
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
#[case("m5.3", "short", 1)]
#[case("m5.3_a", "uncovered", 1)]
#[case("m5.4", "small", 1)]
#[case("m5.7", "hole", 1)]
fn met5(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "m5.7" => &["m5.2"],
        _ => &[],
    };
    pattern("met5", rule, case, count, ignore);
}

/// The n-core implant.
#[rstest]
#[case("ncm.1", "narrow", 2)]
#[case("ncm.2a", "close", 1)]
fn ncm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("ncm", rule, case, count, &[]);
}

/// The nitride poly cut.
#[rstest]
#[case("npc.1", "narrow", 2)]
#[case("npc.2", "close", 1)]
fn npc(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("npc", rule, case, count, &[]);
}

/// The N+ implant in the periphery, the core, and across the core marker's edge,
/// which KLayout reads as outside the marker.
#[rstest]
#[case("nsdm.1", "close", 1)]
#[case("nsdm.2", "narrow", 2)]
#[case("nsdm.3", "across", 1)]
#[case("nsdm.3", "edge", 1)]
#[case("nsdm.4", "across", 1)]
#[case("nsdm.4", "notch", 1)]
#[case("nsdm.5", "core", 2)]
#[case("nsdm.6", "corner", 1)]
#[case("nsdm.6a", "core", 1)]
fn nsdm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("nsdm", rule, case, count, &[]);
}

/// The nitride seal mask.
#[rstest]
#[case("nsm.1", "close", 1)]
#[case("nsm.2", "narrow", 2)]
fn nsm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("nsm", rule, case, count, &[]);
}

/// The manufacturing grid and corner angles: a vertex a nanometre off the grid, and a
/// corner a grid step sharper than the layer may turn.
#[rstest]
#[case("areaid_re_OFFGRID", "vertex", 2)]
#[case("ct_OFFGRID", "vertex", 2)]
#[case("ct_angle", "corner", 1)]
#[case("diff_OFFGRID", "vertex", 2)]
#[case("diff_angle", "corner", 1)]
#[case("diff_angle", "hv", 1)]
#[case("dnwell_OFFGRID", "vertex", 2)]
#[case("dnwell_angle", "corner", 1)]
#[case("hvi_OFFGRID", "vertex", 2)]
#[case("hvi_angle", "corner", 1)]
#[case("hvntm_OFFGRID", "vertex", 2)]
#[case("hvntm_angle", "corner", 1)]
#[case("hvtp_OFFGRID", "vertex", 2)]
#[case("hvtp_angle", "corner", 1)]
#[case("hvtr_OFFGRID", "vertex", 2)]
#[case("hvtr_angle", "corner", 1)]
#[case("li_OFFGRID", "vertex", 2)]
#[case("li_angle", "corner", 1)]
#[case("licon_OFFGRID", "vertex", 2)]
#[case("licon_angle", "corner", 1)]
#[case("lvtn_OFFGRID", "vertex", 2)]
#[case("lvtn_angle", "corner", 1)]
#[case("m1_OFFGRID", "vertex", 2)]
#[case("m1_angle", "corner", 1)]
#[case("m2_OFFGRID", "vertex", 2)]
#[case("m2_angle", "corner", 1)]
#[case("m3_OFFGRID", "vertex", 2)]
#[case("m3_angle", "corner", 1)]
#[case("m4_OFFGRID", "vertex", 2)]
#[case("m4_angle", "corner", 1)]
#[case("m5_OFFGRID", "vertex", 2)]
#[case("m5_angle", "corner", 1)]
#[case("mf_OFFGRID", "vertex", 2)]
#[case("mf_angle", "corner", 1)]
#[case("ncm_OFFGRID", "vertex", 2)]
#[case("ncm_angle", "corner", 1)]
#[case("npc_OFFGRID", "vertex", 2)]
#[case("npc_angle", "corner", 1)]
#[case("nsdm_OFFGRID", "vertex", 2)]
#[case("nsdm_angle", "corner", 1)]
#[case("nsm_OFFGRID", "vertex", 2)]
#[case("nsm_angle", "corner", 1)]
#[case("nwell_OFFGRID", "vertex", 2)]
#[case("nwell_angle", "corner", 1)]
#[case("pad_OFFGRID", "vertex", 2)]
#[case("pad_angle", "corner", 1)]
#[case("poly_OFFGRID", "vertex", 2)]
#[case("poly_angle", "corner", 1)]
#[case("psdm_OFFGRID", "vertex", 2)]
#[case("psdm_angle", "corner", 1)]
#[case("pwbm_OFFGRID", "vertex", 2)]
#[case("pwbm_angle", "corner", 1)]
#[case("pwde_OFFGRID", "vertex", 2)]
#[case("pwde_angle", "corner", 1)]
#[case("pwell_rs_OFFGRID", "vertex", 2)]
#[case("pwell_rs_angle", "corner", 1)]
#[case("rpm_OFFGRID", "vertex", 2)]
#[case("rpm_angle", "corner", 1)]
#[case("tap_OFFGRID", "vertex", 2)]
#[case("tap_angle", "corner", 1)]
#[case("tap_angle", "hv", 1)]
#[case("tunm_OFFGRID", "vertex", 2)]
#[case("tunm_angle", "corner", 1)]
#[case("uhvi_OFFGRID", "vertex", 2)]
#[case("uhvi_angle", "corner", 1)]
#[case("vhvi_OFFGRID", "vertex", 2)]
#[case("vhvi_angle", "corner", 1)]
#[case("via2_OFFGRID", "vertex", 2)]
#[case("via2_angle", "corner", 1)]
#[case("via3_OFFGRID", "vertex", 2)]
#[case("via3_angle", "corner", 1)]
#[case("via4_OFFGRID", "vertex", 2)]
#[case("via4_angle", "corner", 1)]
#[case("via_OFFGRID", "vertex", 2)]
#[case("via_angle", "corner", 1)]
#[case("vpp_OFFGRID", "vertex", 2)]
#[case("vpp_angle", "corner", 1)]
fn offgrid(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("offgrid", rule, case, count, &[]);
}

/// N-well, the dnwell enclosure of its holes, and the high-voltage marker over it.
#[rstest]
#[case("nwell.1", "narrow", 2)]
#[case("nwell.2a", "close", 1)]
#[case("nwell.6", "pocket", 1)]
#[case("nwell.9", "marker", 1)]
fn nwell(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("nwell", rule, case, count, &[]);
}

/// The pad space and the module-cut marker.
#[rstest]
#[case("moduleCut.1", "marker", 1)]
#[case("pad.2", "close", 1)]
fn pad(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("pad", rule, case, count, &[]);
}

/// Poly; in the core, minimum-width lines may run closer.
#[rstest]
#[case("poly.1a", "narrow", 2)]
#[case("poly.2", "close", 1)]
#[case("poly.3", "core", 1)]
fn poly(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("poly", rule, case, count, &[]);
}

/// As nsdm, and never over diffusion together with nsdm.
#[rstest]
#[case("nsdm_psdm_overlap", "diff", 1)]
#[case("psdm.1", "close", 1)]
#[case("psdm.2", "narrow", 2)]
#[case("psdm.3", "across", 1)]
#[case("psdm.3", "edge", 1)]
#[case("psdm.4", "across", 1)]
#[case("psdm.4", "notch", 1)]
#[case("psdm.5", "core", 2)]
#[case("psdm.6", "corner", 1)]
#[case("psdm.6a", "core", 1)]
fn psdm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("psdm", rule, case, count, &[]);
}

/// The p-well drain extension; its space holds under a 20 V marker.
#[rstest]
#[case("pwde.1", "narrow", 2)]
#[case("pwde.2", "vhvi", 1)]
fn pwde(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("pwde", rule, case, count, &[]);
}

/// The redistribution layer: prohibited, so every fixture of it also breaks
/// MR_rdl.CON.1.
#[rstest]
#[case("MR_rdl.CON.1", "present", 1)]
#[case("rdl.1", "narrow", 2)]
#[case("rdl.2", "close", 1)]
fn rdl(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "rdl.1" => &["MR_rdl.CON.1"],
        "rdl.2" => &["MR_rdl.CON.1"],
        _ => &[],
    };
    pattern("rdl", rule, case, count, ignore);
}

/// The precision resistor implant.
#[rstest]
#[case("rpm.1a", "narrow", 2)]
#[case("rpm.2", "close", 1)]
fn rpm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("rpm", rule, case, count, &[]);
}

/// Thick oxide in the periphery, inside or outside diffusion.
#[rstest]
#[case("MR_thkox.CON.1", "straddle", 3)]
#[case("thkox.1", "narrow", 2)]
#[case("thkox.2", "close", 1)]
fn thkox(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("thkox", rule, case, count, &[]);
}

/// The tunnel implant: prohibited, so every fixture of it also breaks MR_tunm.CON.1.
#[rstest]
#[case("MR_tunm.CON.1", "present", 1)]
#[case("tunm.1", "narrow", 2)]
#[case("tunm.2", "close", 1)]
fn tunm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "tunm.1" => &["MR_tunm.CON.1"],
        "tunm.2" => &["MR_tunm.CON.1"],
        _ => &[],
    };
    pattern("tunm", rule, case, count, ignore);
}

/// The ultra-high precision resistor implant.
#[rstest]
#[case("urpm.1a", "narrow", 2)]
#[case("urpm.2", "close", 1)]
fn urpm(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    pattern("urpm", rule, case, count, &[]);
}

/// The via: a bent one also breaks its maximum length.
#[rstest]
#[case("via.1a", "ell", 1)]
#[case("via.1a_a", "narrow", 2)]
#[case("via.1a_b", "long", 1)]
#[case("via.2", "close", 1)]
#[case("via.3", "ring", 8)]
#[case("via.3_a", "ring", 1)]
#[case("via.3_b", "ring", 1)]
#[case("via.4a", "short", 1)]
#[case("via.4a_a", "uncovered", 1)]
#[case("via.5a", "opposite", 1)]
fn via(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via.1a" => &["via.1a_b"],
        _ => &[],
    };
    pattern("via", rule, case, count, ignore);
}

/// The via2: a bent one also breaks its maximum length.
#[rstest]
#[case("via2.1a", "ell", 1)]
#[case("via2.1a_a", "narrow", 2)]
#[case("via2.1a_b", "long", 1)]
#[case("via2.2", "close", 1)]
#[case("via2.3", "ring", 8)]
#[case("via2.3_a", "ring", 1)]
#[case("via2.3_b", "ring", 1)]
#[case("via2.4", "short", 1)]
#[case("via2.4_a", "uncovered", 1)]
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
#[case("via3.1", "ell", 1)]
#[case("via3.1_a", "narrow", 2)]
#[case("via3.1_b", "long", 1)]
#[case("via3.2", "close", 1)]
#[case("via3.4", "short", 1)]
#[case("via3.4_a", "uncovered", 1)]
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
#[case("via4.1", "ell", 1)]
#[case("via4.1_a", "narrow", 2)]
#[case("via4.1_b", "long", 1)]
#[case("via4.2", "close", 1)]
#[case("via4.3", "ring", 8)]
#[case("via4.3_a", "ring", 1)]
#[case("via4.3_b", "ring", 1)]
#[case("via4.4", "short", 1)]
#[case("via4.4_a", "uncovered", 1)]
fn via4(#[case] rule: &str, #[case] case: &str, #[case] count: usize) {
    let ignore: &[&str] = match rule {
        "via4.1" => &["via4.1_b"],
        _ => &[],
    };
    pattern("via4", rule, case, count, ignore);
}
