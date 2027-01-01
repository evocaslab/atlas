//! `atlas validate`: ids, references, duplicates, views, layout sidecars and package imports.

use std::collections::{BTreeMap, BTreeSet};

use crate::load::{Code, Doc, Finding, Workspace};
use crate::model::{Direction, FORMAT, MAX_CORNER_RADIUS, Pick, Relation, View, ViewStyle};
use crate::query::{Index, Predicate, has_id_characters, is_valid_id};

/// The `<name>` of `elements/<name>.yaml`, from a path like `elements/x.yaml`.
fn stem(file: &str) -> &str {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.strip_suffix(".yaml").unwrap_or(name)
}

/// Check the whole model. Findings are sorted by file, then message, so the output is deterministic.
#[must_use]
pub fn validate(ws: &Workspace) -> Vec<Finding> {
    let mut out = Vec::new();
    let aliases: BTreeSet<&str> = ws
        .manifest
        .value
        .imports
        .iter()
        .map(|i| i.alias.as_str())
        .collect();
    manifest(ws, &mut out);
    let ids = elements(ws, &mut out);
    let end = |file: &str, what: &str, reference: &str, out: &mut Vec<Finding>| {
        check_ref(file, what, reference, &ids, &aliases, out);
    };
    for e in &ws.elements {
        if let Some(parent) = &e.value.parent {
            end(&e.file, "parent", parent, &mut out);
        }
    }
    parent_cycles(ws, &mut out);
    relations(ws, &end, &mut out);
    views(ws, &ids, &mut out);
    ignored_direction(ws, &mut out);
    layouts(ws, &mut out);
    crate::context::validate(ws, &mut out);
    crate::walk::lint(ws, &mut out);
    for ex in &ws.manifest.value.exports {
        for id in &ex.elements {
            if !ids.contains(id.as_str()) {
                out.push(Finding::error(Code::UnknownReference,
                    "atlas.yaml",
                    format!("export `{}` lists unknown element `{id}`; add elements/{id}.yaml or remove it", ex.package),
                ));
            }
        }
    }
    out.sort_by(|a, b| (&a.file, a.severity, &a.message).cmp(&(&b.file, b.severity, &b.message)));
    out
}

fn manifest(ws: &Workspace, out: &mut Vec<Finding>) {
    let m = &ws.manifest.value;
    if m.format != FORMAT {
        out.push(Finding::error(
            Code::FormatVersion,
            "atlas.yaml",
            format!("format is `{}`; this atlas reads `{FORMAT}`", m.format),
        ));
    }
    if let Some(r) = m.corner_radius
        && !(0..=MAX_CORNER_RADIUS).contains(&r)
    {
        out.push(Finding::error(
            Code::CornerRadius,
            "atlas.yaml",
            format!("corner_radius {r} is out of range; use 0 to {MAX_CORNER_RADIUS}"),
        ));
    }
    if m.draft {
        out.push(Finding::note(Code::DraftModel,
            "atlas.yaml",
            "draft: true; this model was drafted by `evocaslab-atlas init` from the code, so check it and remove `draft: true` once a human confirms it",
        ));
    }
    let mut seen = BTreeSet::new();
    for i in &m.imports {
        if !is_valid_id(&i.alias) {
            out.push(Finding::error(
                Code::BadId,
                "atlas.yaml",
                format!(
                    "import alias `{}` must use only a-z, 0-9, `.` and `-`",
                    i.alias
                ),
            ));
        }
        if !seen.insert(i.alias.as_str()) {
            out.push(Finding::error(
                Code::DuplicateId,
                "atlas.yaml",
                format!("import alias `{}` is used twice; rename one", i.alias),
            ));
        }
    }
}

/// Check element files; returns the set of element ids.
fn elements<'a>(ws: &'a Workspace, out: &mut Vec<Finding>) -> BTreeSet<&'a str> {
    let mut by_id: BTreeMap<&str, &str> = BTreeMap::new();
    for e in &ws.elements {
        let id = e.value.id.as_str();
        if !is_valid_id(id) {
            out.push(Finding::error(Code::BadId,
                &e.file,
                format!(
                    "id `{id}` must use only a-z, 0-9, `.` and `-` and not be a bool-like word (yes, no, on, off, null ...); rename the id and the file"
                ),
            ));
        }
        if stem(&e.file) != id {
            out.push(Finding::error(Code::IdFileMismatch,
                &e.file,
                format!("id `{id}` does not match the file name; rename the file to elements/{id}.yaml or fix the id"),
            ));
        }
        if let Some(value) = e.value.icon.as_deref()
            && value != "none"
            && evocaslab_atlas_diagram::icons::resolve(value).is_none()
        {
            let names: Vec<&str> = evocaslab_atlas_diagram::icons::ICONS
                .iter()
                .map(|(n, _)| *n)
                .collect();
            out.push(Finding::warning(
                Code::Icon,
                &e.file,
                format!(
                    "icon `{value}` is not drawn; use one of: {}",
                    names.join(", ")
                ),
            ));
        }
        if let Some(first) = by_id.insert(id, e.file.as_str()) {
            out.push(Finding::error(
                Code::DuplicateId,
                &e.file,
                format!(
                    "duplicate element id `{id}` (also in {first}); ids are unique, rename one"
                ),
            ));
        }
    }
    by_id.keys().copied().collect()
}

fn check_ref(
    file: &str,
    what: &str,
    reference: &str,
    ids: &BTreeSet<&str>,
    aliases: &BTreeSet<&str>,
    out: &mut Vec<Finding>,
) {
    if let Some((alias, _)) = reference.split_once(':') {
        if !aliases.contains(alias) {
            out.push(Finding::error(Code::UnknownReference,
                file,
                format!("{what} `{reference}` uses import alias `{alias}`, which atlas.yaml does not declare; add it under `imports`"),
            ));
        }
    } else if !ids.contains(reference) {
        out.push(Finding::error(Code::UnknownReference,
            file,
            format!("{what} `{reference}` is not an element; add elements/{reference}.yaml or fix the id"),
        ));
    }
}

fn parent_cycles(ws: &Workspace, out: &mut Vec<Finding>) {
    let parent: BTreeMap<&str, &str> = ws
        .elements
        .iter()
        .filter_map(|e| e.value.parent.as_deref().map(|p| (e.value.id.as_str(), p)))
        .collect();
    for e in &ws.elements {
        let start = e.value.id.as_str();
        let mut current = start;
        // A chain may run into a cycle that `start` is not part of; that cycle is reported at its own members.
        let mut visited = BTreeSet::from([start]);
        while let Some(&next) = parent.get(current) {
            if next == start {
                out.push(Finding::error(
                    Code::ParentCycle,
                    &e.file,
                    format!(
                        "`{start}` is its own ancestor through `parent`; remove one parent link"
                    ),
                ));
                break;
            }
            if !visited.insert(next) {
                break;
            }
            current = next;
        }
    }
}

/// Checks that a reference names an element or an import: `(file, what, reference, findings)`.
type RefCheck<'a> = dyn Fn(&str, &str, &str, &mut Vec<Finding>) + 'a;

fn relations(ws: &Workspace, end: &RefCheck<'_>, out: &mut Vec<Finding>) {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for r in &ws.relations {
        let v = &r.value;
        end(&r.file, "from", &v.from, out);
        end(&r.file, "to", &v.to, out);
        if stem(&r.file) != v.id {
            out.push(Finding::error(
                Code::IdFileMismatch,
                &r.file,
                format!(
                    "id `{}` does not match the file name; rename the file to relations/{}.yaml",
                    v.id, v.id
                ),
            ));
        }
        if let Some(first) = seen.insert(v.id.as_str(), r.file.as_str()) {
            out.push(Finding::error(
                Code::DuplicateId,
                &r.file,
                format!("duplicate relation id `{}` (also in {first})", v.id),
            ));
        }
        if v.from == v.to {
            out.push(Finding::warning(
                Code::SelfRelation,
                &r.file,
                format!("`{}` relates to itself; remove it or fix `to`", v.from),
            ));
        }
        if let Some(c) = v.color.as_deref()
            && !crate::model::is_hex_colour(c)
        {
            out.push(Finding::warning(
                Code::RelationColor,
                &r.file,
                format!(
                    "color `{c}` of `{}` is not `#RRGGBB`; the line keeps its usual colour",
                    v.id
                ),
            ));
        }
        if !v.from.contains(':') && !v.to.contains(':') {
            let verb =
                v.id.strip_prefix(&format!("{}--", v.from))
                    .and_then(|rest| rest.strip_suffix(&format!("--{}", v.to)));
            if verb.is_none_or(|x| !has_id_characters(x)) {
                out.push(Finding::error(
                    Code::RelationId,
                    &r.file,
                    format!(
                        "id `{}` must be `{}--<verb>--{}`; fix the id and the file name",
                        v.id, v.from, v.to
                    ),
                ));
            }
        } else if !is_valid_id(&v.id) {
            out.push(Finding::error(
                Code::BadId,
                &r.file,
                format!("relation id `{}` must use only a-z, 0-9, `.` and `-`", v.id),
            ));
        }
    }
}

/// A timeline view lists steps of known elements; no other view lists any.
fn timeline_steps(v: &Doc<View>, ids: &BTreeSet<&str>, out: &mut Vec<Finding>) {
    let view = &v.value;
    let timeline = view.style == Some(ViewStyle::Timeline);
    if timeline == view.steps.is_empty() {
        let message = if timeline {
            "a timeline view draws its `steps`, and there are none; list them"
        } else {
            "`steps` is drawn only by `style: timeline`; set the style or remove the list"
        };
        out.push(Finding::error(Code::ViewPredicate, &v.file, message));
    }
    for step in &view.steps {
        if !ids.contains(step.element.as_str()) {
            out.push(Finding::error(
                Code::UnknownReference,
                &v.file,
                format!("step names unknown element `{}`; fix the id", step.element),
            ));
        }
    }
}

/// A box view is drawn left to right: another `direction` is read only by flowchart and state views (a timeline has
/// its own reading of it).
fn ignored_direction(ws: &Workspace, out: &mut Vec<Finding>) {
    for v in &ws.views {
        if v.value.direction.is_some_and(|d| d != Direction::Lr)
            && v.value.style != Some(ViewStyle::Timeline)
            && !crate::export::is_flow(ws, &v.value.id)
        {
            out.push(Finding::warning(
                Code::DirectionIgnored,
                &v.file,
                "`render` draws a box view left to right and ignores this `direction` (the Mermaid export reads it)",
            ));
        }
    }
}

fn views(ws: &Workspace, ids: &BTreeSet<&str>, out: &mut Vec<Finding>) {
    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for v in &ws.views {
        let view = &v.value;
        if !is_valid_id(&view.id) {
            out.push(Finding::error(
                Code::BadId,
                &v.file,
                format!("view id `{}` must use only a-z, 0-9, `.` and `-`", view.id),
            ));
        }
        if stem(&v.file) != view.id {
            out.push(Finding::error(
                Code::IdFileMismatch,
                &v.file,
                format!(
                    "id `{}` does not match the file name; rename the file to views/{}.yaml",
                    view.id, view.id
                ),
            ));
        }
        if let Some(first) = seen.insert(view.id.as_str(), v.file.as_str()) {
            out.push(Finding::error(
                Code::DuplicateId,
                &v.file,
                format!("duplicate view id `{}` (also in {first})", view.id),
            ));
        }
        if let Some(r) = view.corner_radius
            && !(0..=MAX_CORNER_RADIUS).contains(&r)
        {
            out.push(Finding::error(
                Code::CornerRadius,
                &v.file,
                format!(
                    "view `{}`: corner_radius {r} is out of range; use 0 to {MAX_CORNER_RADIUS}",
                    view.id
                ),
            ));
        }
        timeline_steps(v, ids, out);
        if view.style != Some(ViewStyle::Timeline) && view.include.is_empty() {
            out.push(Finding::error(Code::ViewPredicate, &v.file, "`include` is empty, so the view shows nothing; add a predicate such as `parent = <id>`"));
        }
        for (list, label) in [(&view.include, "include"), (&view.exclude, "exclude")] {
            for text in list {
                match Predicate::parse(text) {
                    Ok(p) => {
                        for id in p.referenced_ids() {
                            if !ids.contains(id) {
                                out.push(Finding::error(
                                    Code::UnknownReference,
                                    &v.file,
                                    format!(
                                        "{label} `{text}` names unknown element `{id}`; fix the id"
                                    ),
                                ));
                            }
                        }
                    }
                    Err(message) => {
                        out.push(Finding::error(
                            Code::ViewPredicate,
                            &v.file,
                            format!("{label}: {message}"),
                        ));
                    }
                }
            }
        }
    }
    let index = Index::new(ws);
    for v in &ws.views {
        if index
            .view_members(&v.value.include, &v.value.exclude)
            .is_empty()
            && !v.value.include.is_empty()
        {
            out.push(Finding::warning(
                Code::EmptyView,
                &v.file,
                "the view matches no element; check its predicates",
            ));
        }
    }
    guard_like_labels(ws, &index, out);
    default_outcomes(ws, out);
    decision_blocks(ws, out);
    missing_languages(ws, &index, out);
    let view_ids: BTreeSet<&str> = ws.views.iter().map(|v| v.value.id.as_str()).collect();
    for e in &ws.elements {
        if let Some(c) = &e.value.calls
            && !view_ids.contains(c.as_str())
        {
            out.push(Finding::error(
                Code::UnknownReference,
                &e.file,
                format!("`calls: {c}` names no view; add views/{c}.yaml or fix the id"),
            ));
        }
    }
}

/// Words that are a branch condition, not an event or a verb.
const GUARD_WORDS: [&str; 7] = ["yes", "no", "else", "otherwise", "true", "false", "default"];

/// Whether a relation `label` reads as a guard: a condition word or a bracketed text.
fn looks_like_guard(label: &str) -> bool {
    let t = label.trim();
    (t.starts_with('[') && t.ends_with(']')) || GUARD_WORDS.contains(&t.to_lowercase().as_str())
}

/// In a flow or state view the condition of an arrow is its `guard` (drawn `[guard]` and exported as the Mermaid edge
/// text); a `label` that only holds a condition ("yes", "[else]") hides it from both.
fn guard_like_labels(ws: &Workspace, index: &Index<'_>, out: &mut Vec<Finding>) {
    let mut warned: BTreeSet<&str> = BTreeSet::new();
    for v in &ws.views {
        if !crate::export::is_flow(ws, &v.value.id) {
            continue;
        }
        let kind = if v.value.style == Some(ViewStyle::State) {
            "state"
        } else {
            "flow"
        };
        let members = index.view_members(&v.value.include, &v.value.exclude);
        for r in &ws.relations {
            let rel = &r.value;
            let Some(label) = rel.label.as_deref() else {
                continue;
            };
            if rel.guard.is_none()
                && looks_like_guard(label)
                && members.contains(rel.from.as_str())
                && members.contains(rel.to.as_str())
                && warned.insert(rel.id.as_str())
            {
                out.push(Finding::warning(Code::GuardInLabel,
                    &r.file,
                    format!(
                        "label `{label}` looks like a guard in {kind} view `{}`; put the condition in `guard:` (drawn `[guard]`, exported as the edge text) and keep `label` for the event",
                        v.value.id
                    ),
                ));
            }
        }
    }
}

/// `default: true` marks the one `else` outcome of a decision: not two of them, and not out of anything else.
fn default_outcomes(ws: &Workspace, out: &mut Vec<Finding>) {
    let mut first: BTreeMap<&str, &str> = BTreeMap::new();
    for r in ws.relations.iter().filter(|r| r.value.default) {
        let from = r.value.from.as_str();
        let source = ws.elements.iter().find(|e| e.value.id == from);
        if source.is_some_and(|e| !e.value.tags.iter().any(|t| t == "decision")) {
            out.push(Finding::error(
                Code::DecisionDefault,
                &r.file,
                format!(
                    "`default: true` on an arrow out of `{from}`, which is not tagged `decision`"
                ),
            ));
        }
        if let Some(other) = first.insert(from, r.file.as_str()) {
            out.push(Finding::error(
                Code::DecisionDefault,
                &r.file,
                format!("`{from}` has a second default outcome (the first is in {other})"),
            ));
        }
    }
}

/// The `decision:` block of an element: only on a `decision`, `cases` and the outcome guards agree, and every outcome
/// has a guard or is the default.
fn decision_blocks(ws: &Workspace, out: &mut Vec<Finding>) {
    for e in &ws.elements {
        let el = &e.value;
        let Some(block) = &el.decision else { continue };
        if !el.tags.iter().any(|t| t == "decision") {
            out.push(Finding::error(
                Code::DecisionPick,
                &e.file,
                format!(
                    "`{}` has a `decision:` block but is not tagged `decision`",
                    el.id
                ),
            ));
            continue;
        }
        let arrows: Vec<_> = ws
            .relations
            .iter()
            .filter(|r| r.value.from == el.id)
            .collect();
        for r in &arrows {
            if r.value.guard.is_none() && !r.value.default {
                out.push(Finding::warning(
                    Code::DecisionGuard,
                    &r.file,
                    format!(
                        "an outcome of `{}` has neither a `guard` nor `default: true`",
                        el.id
                    ),
                ));
            }
        }
        let guards: Vec<String> = arrows
            .iter()
            .filter_map(|r| r.value.guard.as_deref())
            .map(str::to_lowercase)
            .collect();
        if block.pick == Pick::First && block.cases.is_empty() {
            out.push(Finding::error(
                Code::DecisionCases,
                &e.file,
                format!(
                    "`{}` picks `first` but lists no `cases` to say the order",
                    el.id
                ),
            ));
        }
        let cases: Vec<String> = block.cases.iter().map(|c| c.to_lowercase()).collect();
        for case in block
            .cases
            .iter()
            .filter(|c| !guards.contains(&c.to_lowercase()))
        {
            out.push(Finding::error(
                Code::DecisionCases,
                &e.file,
                format!(
                    "case `{case}` of `{}` has no outcome arrow with that guard",
                    el.id
                ),
            ));
        }
        if !cases.is_empty() {
            for r in &arrows {
                if let Some(g) = r
                    .value
                    .guard
                    .as_deref()
                    .filter(|g| !cases.contains(&g.to_lowercase()))
                {
                    out.push(Finding::error(
                        Code::DecisionCases,
                        &r.file,
                        format!("guard `{g}` is not one of the `cases` of `{}`", el.id),
                    ));
                }
            }
        }
        if block.pick == Pick::Any && !arrows.iter().any(|r| r.value.default) {
            out.push(Finding::warning(
                Code::DecisionDefault,
                &e.file,
                format!(
                    "`{}` picks `any` but has no `default: true` outcome for when no guard holds",
                    el.id
                ),
            ));
        }
    }
}

fn layouts(ws: &Workspace, out: &mut Vec<Finding>) {
    let ids: BTreeSet<&str> = ws.elements.iter().map(|e| e.value.id.as_str()).collect();
    let view_ids: BTreeSet<&str> = ws.views.iter().map(|v| v.value.id.as_str()).collect();
    for l in &ws.layouts {
        let layout = &l.value;
        if stem(&l.file) != layout.view {
            out.push(Finding::error(
                Code::IdFileMismatch,
                &l.file,
                format!(
                    "view `{}` does not match the file name; rename the file to layout/{}.yaml",
                    layout.view, layout.view
                ),
            ));
        }
        if !view_ids.contains(layout.view.as_str()) {
            out.push(Finding::error(
                Code::UnknownReference,
                &l.file,
                format!(
                    "view `{}` does not exist; add views/{}.yaml or delete this sidecar",
                    layout.view, layout.view
                ),
            ));
        }
        for id in layout.nodes.keys() {
            if !ids.contains(id.as_str()) {
                out.push(Finding::warning(Code::StaleLayout,
                    &l.file,
                    format!("position for unknown element `{id}`; delete the entry (the element was renamed or removed)"),
                ));
            }
        }
    }
}

/// The language of the plain `name`, `label` and `title` fields.
const DEFAULT_LANGUAGE: &str = "en";

/// With `languages:` declared, every text a view draws needs a text in each language but the default one: the
/// The texts of a line that `lang` has no translation of.
fn untranslated(rel: &Relation, lang: &str) -> Vec<&'static str> {
    [
        ("label", rel.label.is_some(), &rel.labels),
        ("guard", rel.guard.is_some(), &rel.guard_labels),
        ("action", rel.action.is_some(), &rel.action_labels),
        (
            "description",
            rel.description.is_some(),
            &rel.description_labels,
        ),
    ]
    .into_iter()
    .filter(|(_, set, labels)| *set && !labels.contains_key(lang))
    .map(|(what, ..)| what)
    .collect()
}

/// `labels` of the view, of each member element (and its `description-labels`), of each relation between members
/// (`labels`, `guard-labels`, `action-labels`), and the `lane-labels` of free lane names. One warning per file and
/// language, so `--strict` fails until the translation is complete.
fn missing_languages(ws: &Workspace, index: &Index<'_>, out: &mut Vec<Finding>) {
    let m = &ws.manifest.value;
    if m.languages.is_empty() {
        return;
    }
    let default = m.default_language.as_deref().unwrap_or(DEFAULT_LANGUAGE);
    if !m.languages.iter().any(|l| l == default) {
        out.push(Finding::warning(Code::DefaultLanguage,
            "atlas.yaml",
            format!("`default-language: {default}` is not in `languages`; add it or name the language of the plain texts"),
        ));
    }
    let wanted: Vec<&str> = m
        .languages
        .iter()
        .map(String::as_str)
        .filter(|l| *l != default)
        .collect();
    let mut gaps: BTreeMap<(String, &str), BTreeSet<String>> = BTreeMap::new();
    let mut note = |file: &str, lang: &str, what: String| {
        if let Some(l) = wanted.iter().find(|w| **w == lang) {
            gaps.entry((file.to_owned(), *l)).or_default().insert(what);
        }
    };
    let mut seen_elements: BTreeSet<&str> = BTreeSet::new();
    let mut seen_relations: BTreeSet<&str> = BTreeSet::new();
    for v in &ws.views {
        for l in &wanted {
            if !v.value.labels.contains_key(*l) {
                note(&v.file, l, "title".to_owned());
            }
        }
        for l in &wanted {
            if v.value.lane_title.is_some() && !v.value.lane_title_labels.contains_key(*l) {
                note(&v.file, l, "lane title".to_owned());
            }
        }
        let flow = crate::export::is_flow(ws, &v.value.id);
        let members = index.view_members(&v.value.include, &v.value.exclude);
        for e in &ws.elements {
            let el = &e.value;
            // a timeline also draws the elements its steps name
            if !members.contains(el.id.as_str())
                && !v.value.steps.iter().any(|s| s.element == el.id)
            {
                continue;
            }
            if seen_elements.insert(el.id.as_str()) {
                for l in &wanted {
                    if !el.labels.contains_key(*l) {
                        note(&e.file, l, "name".to_owned());
                    }
                    if el.description.is_some() && !el.description_labels.contains_key(*l) {
                        note(&e.file, l, "description".to_owned());
                    }
                }
            }
            if flow
                && let Some(lane) = &el.lane
                && !members.contains(lane.as_str())
            {
                for l in &wanted {
                    if !v
                        .value
                        .lane_labels
                        .get(lane)
                        .is_some_and(|m| m.contains_key(*l))
                    {
                        note(&v.file, l, format!("lane `{lane}`"));
                    }
                }
            }
        }
        for r in &ws.relations {
            let rel = &r.value;
            if !members.contains(rel.from.as_str())
                || !members.contains(rel.to.as_str())
                || !seen_relations.insert(rel.id.as_str())
            {
                continue;
            }
            for l in &wanted {
                for what in untranslated(rel, l) {
                    note(&r.file, l, what.to_owned());
                }
            }
        }
    }
    for ((file, lang), what) in gaps {
        out.push(Finding::warning(Code::MissingTranslation,
            &file,
            format!(
                "no `{lang}` text for {}; add it under `labels`, `description-labels`, `guard-labels`, `action-labels` or `lane-labels` (`languages` lists `{lang}`)",
                what.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ));
    }
}
