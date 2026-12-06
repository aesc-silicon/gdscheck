// SPDX-FileCopyrightText: 2026 aesc silicon
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shapes drawn with no area: a polygon or box whose vertices enclose nothing, a path
//! of no width, or a path whose points all coincide.  The merge never sees them, so the
//! flattener records them, on every layer, when a rule asks; the rule reads its
//! `layers`, or every layer when it names none - KLayout's `zeroarea.rb` reads them all.

use crate::layout::FlatLayout;
use crate::pdk::RuleDefinition;
use crate::violation::Violation;

pub fn run(rule: &RuleDefinition, layout: &FlatLayout, dbu_to_um: f64) -> Vec<Violation> {
    println!(
        "[{}] Checking zero_area on {}",
        rule.id,
        if rule.layers.is_empty() {
            "every layer".to_string()
        } else {
            rule.layers
                .iter()
                .map(|l| l.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    );
    let reads = |layer: i16, datatype: i16| {
        rule.layers.is_empty()
            || rule
                .layers
                .iter()
                .any(|l| (l.gds_layer as i16, l.gds_datatype as i16) == (layer, datatype))
    };
    let mut hits: Vec<_> = layout
        .zero_area()
        .iter()
        .filter(|z| reads(z.layer, z.datatype))
        .copied()
        .collect();
    hits.sort_unstable_by_key(|z| (z.layer, z.datatype, z.x, z.y));
    hits.into_iter()
        .map(|z| {
            let (x, y) = (z.x as f64 * dbu_to_um, z.y as f64 * dbu_to_um);
            Violation::point(
                &rule.id,
                "Zero-area shape",
                format!(
                    "{}/{}: shape with no area at ({x:.4}, {y:.4}) µm",
                    z.layer, z.datatype
                ),
                x,
                y,
            )
        })
        .collect()
}
