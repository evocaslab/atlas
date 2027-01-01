//! View predicates and their evaluation over the model.
//!
//! Grammar (one string per list entry): `parent = <id>`, `kind = <kind>`, `tag = <tag>`, `neighbours(<predicate>)`
//! (elements linked by a relation to a match, without the matches), `depends-on(<id>)` (everything `<id>` reaches
//! through relations, transitively, without `<id>`).

use std::collections::{BTreeMap, BTreeSet};

use crate::load::Workspace;
use crate::model::Kind;

/// One parsed predicate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Predicate {
    /// Children of an element.
    Parent(String),
    /// Elements of a kind.
    Kind(Kind),
    /// Elements carrying a tag.
    Tag(String),
    /// Neighbours of the matches of the inner predicate.
    Neighbours(Box<Self>),
    /// Everything reachable from an element.
    DependsOn(String),
}

/// The accepted syntax, for error messages.
pub const SYNTAX: &str =
    "parent = <id> | kind = <kind> | tag = <tag> | neighbours(<predicate>) | depends-on(<id>)";

impl Predicate {
    /// Parse one predicate string.
    ///
    /// # Errors
    ///
    /// A message naming the bad part and the accepted syntax.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        if let Some(inner) = text
            .strip_prefix("neighbours(")
            .and_then(|t| t.strip_suffix(')'))
        {
            return Ok(Self::Neighbours(Box::new(Self::parse(inner)?)));
        }
        if let Some(inner) = text
            .strip_prefix("depends-on(")
            .and_then(|t| t.strip_suffix(')'))
        {
            return Ok(Self::DependsOn(inner.trim().to_owned()));
        }
        let Some((key, value)) = text.split_once('=') else {
            return Err(format!(
                "predicate `{text}` is not understood; use {SYNTAX}"
            ));
        };
        let (key, value) = (key.trim(), value.trim());
        if value.is_empty() {
            return Err(format!(
                "predicate `{text}` has no value after `=`; use {SYNTAX}"
            ));
        }
        match key {
            "parent" => Ok(Self::Parent(value.to_owned())),
            "tag" => Ok(Self::Tag(value.to_owned())),
            "kind" => Kind::ALL
                .into_iter()
                .find(|k| k.as_str() == value)
                .map(Self::Kind)
                .ok_or_else(|| {
                    let all: Vec<&str> = Kind::ALL.iter().map(|k| k.as_str()).collect();
                    format!(
                        "unknown kind `{value}` in `{text}`; use one of {}",
                        all.join(", ")
                    )
                }),
            _ => Err(format!(
                "unknown predicate key `{key}` in `{text}`; use {SYNTAX}"
            )),
        }
    }

    /// Element ids this predicate names (to check that they exist).
    #[must_use]
    pub fn referenced_ids(&self) -> Vec<&str> {
        match self {
            Self::Parent(id) | Self::DependsOn(id) => vec![id.as_str()],
            Self::Neighbours(inner) => inner.referenced_ids(),
            Self::Kind(_) | Self::Tag(_) => Vec::new(),
        }
    }
}

/// Read access to the model by id.
#[derive(Debug)]
pub struct Index<'a> {
    ws: &'a Workspace,
    /// Relation ends `(from, to)` in file order.
    edges: Vec<(&'a str, &'a str)>,
}

impl<'a> Index<'a> {
    /// Index a loaded workspace.
    #[must_use]
    pub fn new(ws: &'a Workspace) -> Self {
        let edges = ws
            .relations
            .iter()
            .map(|r| (r.value.from.as_str(), r.value.to.as_str()))
            .collect();
        Self { ws, edges }
    }

    /// Ids of all elements.
    #[must_use]
    pub fn all_ids(&self) -> BTreeSet<&'a str> {
        self.ws
            .elements
            .iter()
            .map(|e| e.value.id.as_str())
            .collect()
    }

    /// Ids matching one predicate.
    #[must_use]
    pub fn eval(&self, predicate: &Predicate) -> BTreeSet<&'a str> {
        match predicate {
            Predicate::Parent(p) => self
                .ws
                .elements
                .iter()
                .filter(|e| e.value.parent.as_deref() == Some(p.as_str()))
                .map(|e| e.value.id.as_str())
                .collect(),
            Predicate::Kind(k) => self
                .ws
                .elements
                .iter()
                .filter(|e| e.value.kind == *k)
                .map(|e| e.value.id.as_str())
                .collect(),
            Predicate::Tag(t) => self
                .ws
                .elements
                .iter()
                .filter(|e| e.value.tags.iter().any(|x| x == t))
                .map(|e| e.value.id.as_str())
                .collect(),
            Predicate::Neighbours(inner) => {
                let matches = self.eval(inner);
                let all = self.all_ids();
                self.edges
                    .iter()
                    .flat_map(|&(from, to)| {
                        let mut found = Vec::new();
                        if matches.contains(from) && !matches.contains(to) {
                            found.push(to);
                        }
                        if matches.contains(to) && !matches.contains(from) {
                            found.push(from);
                        }
                        found
                    })
                    .filter(|id| all.contains(id))
                    .collect()
            }
            Predicate::DependsOn(root) => {
                let mut graph: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
                for &(from, to) in &self.edges {
                    graph.entry(from).or_default().push(to);
                }
                let mut seen: BTreeSet<&str> = BTreeSet::new();
                let mut stack = vec![root.as_str()];
                while let Some(id) = stack.pop() {
                    for &next in graph.get(id).map_or(&[][..], Vec::as_slice) {
                        if next != root.as_str() && seen.insert(next) {
                            stack.push(next);
                        }
                    }
                }
                let all = self.all_ids();
                seen.into_iter().filter(|id| all.contains(id)).collect()
            }
        }
    }

    /// Everything that reaches `root` through relations, transitively, without `root` (who uses it).
    #[must_use]
    pub fn used_by(&self, root: &str) -> BTreeSet<&'a str> {
        self.reach(&[root], false)
    }

    /// What a change to `root` can break: everything that reaches `root` or one of its descendants (children,
    /// transitively), transitively, without the subtree itself.
    #[must_use]
    pub fn impact(&self, root: &str) -> BTreeSet<&'a str> {
        let subtree = self.subtree(root);
        let roots: Vec<&str> = subtree.iter().copied().collect();
        let mut found = self.reach(&roots, false);
        for id in &subtree {
            found.remove(id);
        }
        found
    }

    /// `root` and all its descendants through `parent`.
    fn subtree(&self, root: &str) -> BTreeSet<&'a str> {
        let mut seen: BTreeSet<&'a str> = self
            .ws
            .elements
            .iter()
            .filter(|e| e.value.id == root)
            .map(|e| e.value.id.as_str())
            .collect();
        loop {
            let before = seen.len();
            for e in &self.ws.elements {
                if e.value.parent.as_deref().is_some_and(|p| seen.contains(p)) {
                    seen.insert(e.value.id.as_str());
                }
            }
            if seen.len() == before {
                return seen;
            }
        }
    }

    /// Ids reached from `roots` along relations (`forward`) or against them, without the roots.
    fn reach(&self, roots: &[&str], forward: bool) -> BTreeSet<&'a str> {
        let mut graph: BTreeMap<&str, Vec<&'a str>> = BTreeMap::new();
        for &(from, to) in &self.edges {
            if forward {
                graph.entry(from).or_default().push(to);
            } else {
                graph.entry(to).or_default().push(from);
            }
        }
        let all = self.all_ids();
        let mut seen: BTreeSet<&'a str> = BTreeSet::new();
        let mut stack: Vec<&str> = roots.to_vec();
        while let Some(id) = stack.pop() {
            for &next in graph.get(id).map_or(&[][..], Vec::as_slice) {
                if !roots.contains(&next) && all.contains(next) && seen.insert(next) {
                    stack.push(next);
                }
            }
        }
        seen
    }

    /// The elements a view shows: the union of its includes minus the union of its excludes.
    /// Predicates that do not parse are skipped (`validate` reports them).
    #[must_use]
    pub fn view_members(&self, include: &[String], exclude: &[String]) -> BTreeSet<&'a str> {
        let union = |list: &[String]| -> BTreeSet<&'a str> {
            list.iter()
                .filter_map(|t| Predicate::parse(t).ok())
                .flat_map(|p| self.eval(&p))
                .collect()
        };
        let mut members = union(include);
        for id in union(exclude) {
            members.remove(id);
        }
        members
    }
}

/// Words YAML 1.1 reads as booleans or null; as an id they turn into another value in sloppy parsers.
pub const RESERVED_IDS: [&str; 11] = [
    "y", "n", "yes", "no", "on", "off", "true", "false", "null", "nil", "none",
];

/// A file-name-safe id: non-empty, only `a-z 0-9 . -`, and not a bool-like or null-like word ([`RESERVED_IDS`]).
#[must_use]
pub fn is_valid_id(id: &str) -> bool {
    has_id_characters(id) && !RESERVED_IDS.contains(&id)
}

/// Non-empty and only `a-z 0-9 . -`: what a part of a longer id (a relation's verb) has to be.
pub(crate) fn has_id_characters(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}
