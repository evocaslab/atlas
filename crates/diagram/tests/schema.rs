//! The committed JSON Schema matches the model types.

use std::path::Path;

const COMMITTED: &str = "schemas/diagram.schema.json";

#[test]
fn schema_is_deterministic_and_nonempty() {
    let a = evocaslab_atlas_diagram::schema::json();
    assert_eq!(a, evocaslab_atlas_diagram::schema::json());
    assert!(a.contains("\"nodes\""));
    assert!(a.contains("\"additionalProperties\": false"));
}

#[test]
fn committed_schema_is_current() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(COMMITTED);
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        committed == evocaslab_atlas_diagram::schema::json(),
        "{COMMITTED} is stale: run `cargo run -p evocaslab-atlas-diagram -- schema -o crates/diagram/{COMMITTED}`"
    );
}
