//! Instructions of `layout_themed` in the columns orientation, counted by Callgrind. The benchmark names key the
//! baselines, so renaming one loses its history.
// On the whole file: `#[library_benchmark]` refuses any other attribute on its function.
#![expect(
    clippy::expect_used,
    reason = "a benchmark that cannot build or lay out its input must stop, not count an error path"
)]
#![expect(
    missing_docs,
    reason = "Gungraun's macros generate public modules, functions and constants without docs"
)]

use std::hint::black_box;

use evocaslab_atlas_diagram::layout::{Density, GroupTheme, Layout, Orientation, layout_themed};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};
use evocaslab_atlas_speed::model_yaml;
use gungraun::prelude::*;
use gungraun::{Callgrind, LibraryBenchmarkConfig};

/// Parsing happens here, outside the counted part.
fn parsed(boxes: usize) -> Model {
    Model::parse(&model_yaml(boxes)).expect("the synthetic model parses")
}

// The model is returned too, so that dropping it is not counted.
#[library_benchmark]
#[bench::boxes_50(args = (50), setup = parsed)]
#[bench::boxes_100(args = (100), setup = parsed)]
#[bench::boxes_200(args = (200), setup = parsed)]
fn themed(model: Model) -> (Layout, Model) {
    let drawn = layout_themed(
        black_box(&model),
        FULL_VIEW,
        Density::Normal,
        Orientation::Columns,
        GroupTheme::default(),
    )
    .expect("the synthetic model lays out");
    (black_box(drawn), model)
}

library_benchmark_group!(name = layout, benchmarks = themed);

main!(
    // The cache model is off: only instruction counts are compared (they do not depend on the CPU's caches).
    config = LibraryBenchmarkConfig::default().tool(Callgrind::with_args(["--cache-sim=no"])),
    library_benchmark_groups = layout
);
