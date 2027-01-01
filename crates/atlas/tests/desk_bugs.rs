//! Regression tests of wrong results found by review: validate, walk, flow charts and diff.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use evocaslab_atlas::load::{self, Code, Workspace};
use evocaslab_atlas::{diff, export, validate, walk};

const MANIFEST: &str = "format: atlas/0\nworkspace: t\n";

fn ws(manifest: &str, files: &[(&str, &str)]) -> Workspace {
    let mut all = vec![("atlas.yaml".to_owned(), manifest.to_owned())];
    all.extend(
        files
            .iter()
            .map(|(p, t)| ((*p).to_owned(), (*t).to_owned())),
    );
    load::load_texts(&all).unwrap().0
}

fn found(ws: &Workspace, code: Code) -> Vec<String> {
    validate::validate(ws)
        .into_iter()
        .filter(|f| f.code == code)
        .map(|f| f.message)
        .collect()
}

#[test]
fn an_element_file_that_cannot_be_read_is_an_error_and_the_rest_still_loads() {
    let dir = tempfile::tempdir().unwrap();
    let elements = dir.path().join("elements");
    std::fs::create_dir_all(&elements).unwrap();
    std::fs::write(dir.path().join("atlas.yaml"), MANIFEST).unwrap();
    // Not UTF-8, so reading it as text fails.
    std::fs::write(elements.join("bad.yaml"), [0xff, 0xfe]).unwrap();
    std::fs::write(
        elements.join("good.yaml"),
        "id: good\nkind: component\nname: Good\n",
    )
    .unwrap();

    let (w, findings) = load::load(dir.path()).unwrap();

    let unreadable: Vec<&str> = findings
        .iter()
        .filter(|f| f.code == Code::UnreadableFile)
        .map(|f| f.file.as_str())
        .collect();
    assert_eq!(unreadable, ["elements/bad.yaml"], "{findings:?}");
    let loaded: Vec<&str> = w.elements.iter().map(|d| d.file.as_str()).collect();
    assert_eq!(loaded, ["elements/good.yaml"]);
}

#[test]
fn only_the_members_of_a_parent_cycle_are_their_own_ancestors() {
    let w = ws(
        MANIFEST,
        &[
            (
                "elements/a.yaml",
                "id: a\nkind: component\nname: A\nparent: b\n",
            ),
            (
                "elements/b.yaml",
                "id: b\nkind: component\nname: B\nparent: c\n",
            ),
            (
                "elements/c.yaml",
                "id: c\nkind: component\nname: C\nparent: b\n",
            ),
        ],
    );
    let messages = found(&w, Code::ParentCycle);
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages.iter().all(|m| !m.starts_with("`a`")),
        "{messages:?}"
    );
}

#[test]
fn a_bad_relation_id_is_found_when_an_end_is_imported() {
    let w = ws(
        "format: atlas/0\nworkspace: t\nimports:\n  - {as: ext, package: o/r@^1}\n",
        &[
            ("elements/api.yaml", "id: api\nkind: component\nname: Api\n"),
            (
                "relations/Bad ID.yaml",
                "id: \"Bad ID\"\nfrom: ext:svc\nto: api\n",
            ),
        ],
    );
    assert_eq!(found(&w, Code::BadId).len(), 1);
}

#[test]
fn an_answer_for_the_whole_id_beats_one_for_its_last_part() {
    let step = |id: &str, name: &str, tag: &str| {
        (
            format!("elements/{id}.yaml"),
            format!("id: {id}\nkind: component\nname: {name}\ntags: [{tag}]\nparent: f\n"),
        )
    };
    let arrow = |from: &str, to: &str, guard: &str| {
        (
            format!("relations/{from}--then--{to}.yaml"),
            format!("id: {from}--then--{to}\nfrom: {from}\nto: {to}\n{guard}"),
        )
    };
    let owned = [
        (
            "elements/f.yaml".to_owned(),
            "id: f\nkind: component\nname: F\n".to_owned(),
        ),
        (
            "views/flow.yaml".to_owned(),
            "id: flow\ntitle: F\ninclude: [\"parent = f\"]\nstyle: flow\n".to_owned(),
        ),
        step("r.start", "Request", "initial"),
        step("r.gate", "Green", "decision"),
        step("r.yes", "Shipped", "final"),
        step("r.no", "Held", "final"),
        arrow("r.start", "r.gate", ""),
        arrow("r.gate", "r.yes", "guard: \"yes\"\n"),
        arrow("r.gate", "r.no", "guard: \"no\"\n"),
    ];
    let files: Vec<(&str, &str)> = owned
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let w = ws(MANIFEST, &files);
    let answers = walk::parse_answers(&["r.gate=no".to_owned(), "gate=yes".to_owned()]).unwrap();
    let out = walk::walk(&w, "flow", &answers).unwrap();
    assert_eq!(out.end, walk::End::Final("Held".into()), "{:?}", out.lines);
}

#[test]
fn an_element_that_only_names_a_lane_is_not_drawn_as_a_step() {
    let w = ws(
        MANIFEST,
        &[
            ("elements/f.yaml", "id: f\nkind: component\nname: F\n"),
            (
                "elements/desk.yaml",
                "id: desk\nkind: component\nname: Desk\nparent: f\n",
            ),
            (
                "elements/sort.yaml",
                "id: sort\nkind: component\nname: Sort\nlane: desk\nparent: f\n",
            ),
            (
                "views/v.yaml",
                "id: v\ntitle: V\ninclude: [\"parent = f\"]\nstyle: flow\n",
            ),
        ],
    );
    let chart = export::flow_chart(&w, "v", None, false).unwrap();
    let ids: Vec<&str> = chart.nodes.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(ids, ["sort"]);
    assert_eq!(chart.lanes.len(), 1);
}

#[test]
fn a_changed_workspace_line_style_changes_the_views_that_follow_it() {
    let files = [
        ("elements/a.yaml", "id: a\nkind: component\nname: A\n"),
        (
            "views/v.yaml",
            "id: v\ntitle: V\ninclude: [\"id = a\"]\nstyle: flow\n",
        ),
    ];
    let old = ws(MANIFEST, &files);
    for changed in ["line_style: sharp\n", "corner_radius: 3\n"] {
        let new = ws(&format!("{MANIFEST}{changed}"), &files);
        assert_eq!(diff::diff(&old, &new).changed_views, ["v"], "{changed}");
    }
}

/// A `lane:` may name an element the view does not include: the flow chart then needs a `lane-labels` text for it.
#[test]
fn a_lane_of_a_non_member_without_lane_labels_is_a_missing_translation() {
    let w = ws(
        "format: atlas/0\nworkspace: t\nlanguages: [en, uk]\n",
        &[
            (
                "elements/desk.yaml",
                "id: desk\nkind: component\nname: Desk\n",
            ),
            (
                "elements/sort.yaml",
                "id: sort\nkind: component\nname: Sort\ntags: [final]\nlane: desk\nlabels: {uk: Сорт}\n",
            ),
            (
                "views/v.yaml",
                "id: v\ntitle: V\nlabels: {uk: В}\ninclude: [\"tag = final\"]\nstyle: flow\n",
            ),
        ],
    );
    let messages = found(&w, Code::MissingTranslation);
    assert!(
        messages.iter().any(|m| m.contains("lane `desk`")),
        "{messages:?}"
    );
}

/// `yes` and `no` are the verbs of a decision's lines: only their characters are checked, not the reserved ids.
#[test]
fn a_relation_verb_may_be_a_reserved_word() {
    let element = |id: &str| format!("id: {id}\nkind: component\nname: {id}\n");
    let w = ws(
        MANIFEST,
        &[
            ("elements/ask.yaml", &element("ask")),
            ("elements/go.yaml", &element("go")),
            (
                "relations/ask--yes--go.yaml",
                "id: ask--yes--go\nfrom: ask\nto: go\n",
            ),
            (
                "relations/ask--No--go.yaml",
                "id: ask--No--go\nfrom: ask\nto: go\n",
            ),
        ],
    );
    let messages = found(&w, Code::RelationId);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("ask--No--go"), "{messages:?}");
}

/// A timeline draws the elements its steps name, and the hover text of a line: both need their translations.
#[test]
fn timeline_steps_and_line_descriptions_need_translations() {
    let w = ws(
        "format: atlas/0\nworkspace: t\nlanguages: [en, uk]\n",
        &[
            (
                "elements/pack.yaml",
                "id: pack\nkind: component\nname: Pack\n",
            ),
            (
                "elements/a.yaml",
                "id: a\nkind: component\nname: A\ntags: [final]\nlabels: {uk: А}\n",
            ),
            (
                "elements/b.yaml",
                "id: b\nkind: component\nname: B\ntags: [final]\nlabels: {uk: Б}\n",
            ),
            (
                "relations/a--feeds--b.yaml",
                "id: a--feeds--b\nfrom: a\nto: b\ndescription: nightly\n",
            ),
            (
                "views/day.yaml",
                "id: day\ntitle: Day\nlabels: {uk: День}\nstyle: timeline\nsteps:\n  - {element: pack, at: \"01:00\"}\n",
            ),
            (
                "views/v.yaml",
                "id: v\ntitle: V\nlabels: {uk: В}\ninclude: [\"tag = final\"]\n",
            ),
        ],
    );
    let messages = found(&w, Code::MissingTranslation);
    assert!(
        messages.iter().any(|m| m.contains("for name")),
        "the step's element: {messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains("for description;")),
        "the line: {messages:?}"
    );
}
