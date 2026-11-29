//! The committed JSON Schemas match the model types.

use std::path::Path;

use evocaslab_atlas::schema;

#[test]
fn schemas_are_deterministic_and_deny_unknown_keys() {
    for kind in schema::KINDS {
        let a = schema::json(kind).unwrap_or_default();
        assert_eq!(a, schema::json(kind).unwrap_or_default(), "{kind}");
        assert!(a.contains("\"additionalProperties\": false"), "{kind}");
    }
    assert!(
        schema::json("manifest")
            .unwrap_or_default()
            .contains("\"workspace\"")
    );
    assert!(schema::json("nope").is_none());
}

#[test]
fn committed_schemas_are_current() {
    for kind in schema::KINDS {
        let name = schema::file_name(kind);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(&name);
        let committed = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            Some(committed) == schema::json(kind),
            "{name} is stale: run `cargo run -p evocaslab-atlas -- schema {kind} -o crates/atlas/{name}`"
        );
    }
}
