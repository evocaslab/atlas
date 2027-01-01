//! `validate --json`, `check --json`: one object with a `diagnostics` list.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
}

/// A made-up workspace with one parse error (a known line), one broken reference and one warning.
fn broken() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            ("elements/s.yaml", "id: s\nkind: system\nname: S\n"),
            ("elements/x.yaml", "id: x\nkind: system\nnam: X\n"),
            (
                "relations/s--reads--gone.yaml",
                "id: s--reads--gone\nfrom: s\nto: gone\n",
            ),
            (
                "views/v.yaml",
                "id: v\ntitle: V\ninclude: [\"tag = none\"]\n",
            ),
        ],
    );
    dir
}

/// Exit code, stdout, stderr of the binary run on `ws`.
fn atlas(args: &[&str], ws: &Path) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .arg(ws)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn validate_json_matches_the_golden_line() {
    let dir = broken();
    let (code, stdout, stderr) = atlas(&["validate", "--json"], dir.path());
    assert_eq!(code, Some(1));
    assert_eq!(stderr, "");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/validate-errors.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::write(&path, &stdout).unwrap();
    }
    assert_eq!(stdout, fs::read_to_string(&path).unwrap());
}

#[test]
fn json_mode_keeps_the_exit_codes_of_text_mode() {
    let dir = broken();
    assert_eq!(atlas(&["validate"], dir.path()).0, Some(1));
    let clean = tempfile::tempdir().unwrap();
    write(
        clean.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            ("elements/s.yaml", "id: s\nkind: system\nname: S\n"),
            (
                "views/v.yaml",
                "id: v\ntitle: V\ninclude: [\"tag = none\"]\n",
            ),
        ],
    );
    // A warning only: 0, and 1 with --strict.
    assert_eq!(atlas(&["validate", "--json"], clean.path()).0, Some(0));
    let (code, stdout, _) = atlas(&["validate", "--json", "--strict"], clean.path());
    assert_eq!(code, Some(1));
    let value: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["summary"]["warnings"], 1);
}

#[test]
fn check_json_lists_tag_findings_too() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            (
                "elements/s.yaml",
                "id: s\nkind: system\nname: S\nsources: [{kind: folder, ref: not-there}]\n",
            ),
            ("views/v.yaml", "id: v\ntitle: V\ninclude: [\"id = s\"]\n"),
        ],
    );
    for command in ["check", "check-tags"] {
        let (code, stdout, stderr) = atlas(&[command, "--json"], dir.path());
        assert_eq!(code, Some(1), "{command}: {stdout}{stderr}");
        assert_eq!(stdout.lines().count(), 1);
        let value: Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["command"], command);
        let found = value["diagnostics"].as_array().unwrap();
        assert!(
            found
                .iter()
                .any(|d| d["code"] == "dangling-source" && d["file"] == "elements/s.yaml"),
            "{stdout}"
        );
    }
}

#[test]
fn an_unreadable_manifest_is_a_diagnostic_in_json_mode() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[("atlas.yaml", "format: atlas/0\nworkspac: t\n")],
    );
    let (code, stdout, _) = atlas(&["validate", "--json"], dir.path());
    assert_eq!(code, Some(1));
    let value: Value = serde_json::from_str(&stdout).unwrap();
    let first = &value["diagnostics"][0];
    assert_eq!(first["code"], "manifest-unreadable");
    assert_eq!(first["file"], "atlas.yaml");
    assert_eq!(first["line"], 2);
}

/// A workspace that every check passes.
fn clean() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            ("elements/s.yaml", "id: s\nkind: system\nname: S\n"),
            (
                "views/v.yaml",
                "id: v\ntitle: V\ninclude: [\"kind = system\"]\n",
            ),
        ],
    );
    dir
}

#[test]
fn a_missing_workspace_is_not_run() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nonexistent");
    for command in [
        &["check"][..],
        &["validate"],
        &["check-tags"],
        &["context-map"],
        &["failures"],
        &["export", "mermaid"],
        &["render", "v"],
        &["summary", "v"],
        &["walk", "v"],
        &["query", "depends-on", "s"],
    ] {
        let (code, stdout, stderr) = atlas(command, &missing);
        assert_eq!(code, Some(2), "{command:?}: {stdout}{stderr}");
        assert!(stderr.contains("atlas.yaml"), "{command:?}: {stderr}");
    }
    let (code, stdout, _) = atlas(&["check", "--json"], &missing);
    assert_eq!(code, Some(2), "{stdout}");
    let value: Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(value["ok"], false);
    assert_eq!(value["diagnostics"][0]["code"], "manifest-unreadable");
}

#[test]
fn an_unreadable_manifest_file_is_not_run() {
    let dir = tempfile::tempdir().unwrap();
    // A folder where the file belongs cannot be read, also when the tests run as root.
    fs::create_dir_all(dir.path().join("atlas.yaml")).unwrap();
    let (code, stdout, stderr) = atlas(&["check"], dir.path());
    assert_eq!(code, Some(2), "{stdout}{stderr}");
}

#[test]
fn a_missing_named_input_is_not_run() {
    let dir = clean();
    let missing = dir.path().join("nonexistent");
    let missing = missing.to_str().unwrap();
    for command in [
        &["check", "--repo-root", missing][..],
        &["check", "--services", missing],
        &["check-tags", "--repo-root", missing],
        &["check-tags", "--services", missing],
        &["query", "drift", "all", "--repo-root", missing],
        &["context-map", "--page", missing],
        &["failures", "--page", missing],
    ] {
        let (code, stdout, stderr) = atlas(command, dir.path());
        assert_eq!(code, Some(2), "{command:?}: {stdout}{stderr}");
        assert_eq!(stdout, "", "{command:?}");
        assert!(stderr.contains(missing), "{command:?}: {stderr}");
    }
    let (code, _, stderr) = atlas(&["init"], Path::new(missing));
    assert_eq!(code, Some(2), "{stderr}");
}

#[test]
fn named_inputs_that_exist_keep_the_clean_and_findings_codes() {
    let dir = clean();
    let services = dir.path().join("services.yaml");
    fs::write(&services, "units: []\n").unwrap();
    let root = dir.path().to_str().unwrap();
    let flags = [
        "check",
        "--repo-root",
        root,
        "--services",
        services.to_str().unwrap(),
    ];
    let (code, stdout, stderr) = atlas(&flags, dir.path());
    assert_eq!(code, Some(0), "{stdout}{stderr}");
    let (code, stdout, stderr) = atlas(&flags, broken().path());
    assert_eq!(code, Some(1), "{stdout}{stderr}");
}

#[test]
fn no_command_writes_output_from_a_workspace_with_errors() {
    let dir = tempfile::tempdir().unwrap();
    // Everything a view draws is sound; the one error is a relation to an element that is not there.
    write(
        dir.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            ("elements/s.yaml", "id: s\nkind: system\nname: S\n"),
            (
                "relations/s--reads--gone.yaml",
                "id: s--reads--gone\nfrom: s\nto: gone\n",
            ),
            (
                "views/v.yaml",
                "id: v\ntitle: V\ninclude: [\"kind = system\"]\n",
            ),
        ],
    );
    let page = dir.path().join("page.md");
    let text = ["contexts", "relations", "glossary", "failures"]
        .map(|name| format!("<!-- atlas:{name} begin -->\nold\n<!-- atlas:{name} end -->\n"))
        .concat();
    fs::write(&page, &text).unwrap();
    let page_arg = page.to_str().unwrap();
    let out = dir.path().join("out");
    let out_arg = out.to_str().unwrap();

    let commands: [&[&str]; 10] = [
        &["export", "mermaid"],
        &["export", "plantuml"],
        &["export", "likec4"],
        &["export", "diagram", "v", "--output", out_arg],
        &["render", "v"],
        &["render", "v", "--output", out_arg],
        &["context-map"],
        &["context-map", "--page", page_arg, "--write"],
        &["failures"],
        &["failures", "--page", page_arg, "--write"],
    ];
    let mut went_on = Vec::new();
    for args in commands {
        let (code, stdout, stderr) = atlas(args, dir.path());
        let refused = code == Some(1)
            && stdout.is_empty()
            && stderr.contains("the workspace has errors")
            && !out.exists()
            && fs::read_to_string(&page).unwrap() == text;
        if !refused {
            went_on.push(args.join(" "));
        }
        fs::remove_file(&out).unwrap_or_default();
        fs::write(&page, &text).unwrap();
    }
    assert_eq!(went_on, Vec::<String>::new());
}

#[test]
fn agent_help_and_the_format_page_name_the_json_mode() {
    let help = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .arg("agent-help")
        .output()
        .unwrap();
    let help = String::from_utf8(help.stdout).unwrap();
    let page =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/format.md"))
            .unwrap();
    assert!(help.contains("validate [WS] [--strict] [--json]"), "{help}");
    assert!(help.contains("diagnostics"), "{help}");
    assert!(page.contains("evocaslab-atlas validate [dir] [--strict] [--json]"));
    assert!(page.contains("`diagnostics`"));
}

/// A partly loaded model would answer "nothing depends on it": `query` and `summary` refuse and say why.
#[test]
fn query_and_summary_refuse_a_workspace_with_errors_and_print_them() {
    let dir = broken();
    for command in [&["summary", "v"][..], &["query", "depends-on", "s"]] {
        let (code, stdout, stderr) = atlas(command, dir.path());
        assert_eq!(code, Some(1), "{command:?}: {stdout}{stderr}");
        assert_eq!(stdout, "", "{command:?}");
        assert!(stderr.contains("elements/x.yaml"), "{command:?}: {stderr}");
    }
}
