//! Synthetic inputs of the atlas benchmarks. The benchmarks are in `benches/`; how to run them is in the README.

use std::fmt::Write as _;

/// A made-up model with `boxes` boxes in all four columns, as YAML: a fifth sources, two fifths collectors, a fifth
/// outputs and a fifth consumers. Each output and each consumer has two incoming lines, spread so that lines cross.
///
/// The same `boxes` gives the same text. `boxes` must be a multiple of five that 3 does not divide, at least ten.
#[must_use]
pub fn model_yaml(boxes: usize) -> String {
    let fifth = boxes / 5;
    let collectors = 2 * fifth;
    let mut nodes = String::new();
    let mut edges = String::new();
    // Writing to a `String` cannot fail, so the results are dropped.
    for i in 0..fifth {
        _ = writeln!(
            nodes,
            "  - {{id: s{i}, kind: source, label: \"Source {i}\", color: auto}}"
        );
    }
    for i in 0..collectors {
        let (a, b) = (i % fifth, (i * 7 + 3) % fifth);
        let second = if a == b {
            String::new()
        } else {
            format!(", s{b}")
        };
        _ = writeln!(
            nodes,
            "  - {{id: c{i}, kind: document, label: \"Report {i}\", sources: [s{a}{second}]}}"
        );
    }
    for i in 0..fifth {
        _ = writeln!(
            nodes,
            "  - {{id: o{i}, kind: program, role: output, label: \"Service {i}\", unknown: true}}"
        );
        _ = writeln!(
            nodes,
            "  - {{id: u{i}, kind: operation, role: consumer, label: \"Desk {i}\", unknown: true}}"
        );
        // Steps of 3 through the collectors and the outputs, so neighbours in one column feed boxes far apart.
        for k in [2 * i, 2 * i + 1] {
            let from = (k * 3) % collectors;
            _ = writeln!(edges, "  - {{from: c{from}, to: o{i}}}");
        }
        for from in [(i * 3) % fifth, (i * 3 + 1) % fifth] {
            _ = writeln!(edges, "  - {{from: o{from}, to: u{i}}}");
        }
    }
    format!("title: \"Synthetic {boxes} boxes\"\nnodes:\n{nodes}edges:\n{edges}")
}

#[cfg(test)]
mod tests {
    use evocaslab_atlas_diagram::layout::{Density, GroupTheme, Orientation, layout_themed};
    use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
    use evocaslab_atlas_diagram::validate::validate;

    use super::model_yaml;

    #[test]
    fn each_size_is_a_valid_model_drawn_in_columns() {
        for boxes in [50, 200] {
            let model = Model::parse(&model_yaml(boxes)).unwrap();
            assert!(validate(&model).is_empty(), "{:?}", validate(&model));
            let drawn = layout_themed(
                &model,
                FULL_VIEW,
                Density::Normal,
                Orientation::Columns,
                GroupTheme::default(),
            )
            .unwrap();
            assert_eq!(drawn.nodes.len(), boxes);
            assert_eq!(drawn.warnings, Vec::<String>::new());
        }
    }
}
