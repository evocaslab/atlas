//! The `atlas/0` file shapes: manifest, elements, relations, views and layout sidecars.
//!
//! Every struct denies unknown fields, so a typo in a key is an error with the file name, not a silently ignored line.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

/// The format marker every manifest must carry.
pub const FORMAT: &str = "atlas/0";

/// What an element is, in C4 words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A software system.
    System,
    /// A deployable or runnable part of a system.
    Container,
    /// A part inside a container.
    Component,
    /// A human.
    Person,
    /// A system outside the workspace.
    ExternalSystem,
    /// A database, file store or queue.
    Store,
}

impl Kind {
    /// Every kind, in the order the docs list them.
    pub const ALL: [Self; 6] = [
        Self::System,
        Self::Container,
        Self::Component,
        Self::Person,
        Self::ExternalSystem,
        Self::Store,
    ];

    /// The kebab-case name used in the files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Container => "container",
            Self::Component => "component",
            Self::Person => "person",
            Self::ExternalSystem => "external-system",
            Self::Store => "store",
        }
    }
}

/// What a source tag points at in the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// A repository as `owner/name`.
    Repo,
    /// A Cargo crate directory such as `crates/web-api`.
    Crate,
    /// A service key in a compose file.
    ComposeService,
    /// A unit name listed in `infra/services.yaml`.
    SystemdUnit,
    /// A directory, relative to the repo root.
    Folder,
    /// A file, relative to the repo root (`~/` allowed).
    File,
    /// A database table (not checked yet).
    Table,
    /// A code symbol (not checked yet).
    Symbol,
}

impl SourceKind {
    /// The kebab-case name used in the files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::Crate => "crate",
            Self::ComposeService => "compose-service",
            Self::SystemdUnit => "systemd-unit",
            Self::Folder => "folder",
            Self::File => "file",
            Self::Table => "table",
            Self::Symbol => "symbol",
        }
    }
}

/// One source tag of an element.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// What the tag points at.
    pub kind: SourceKind,
    /// The reference, interpreted by `kind`.
    #[serde(rename = "ref")]
    pub reference: String,
}

/// A link from an element to a backlog item, practice or runbook.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// Free word such as `backlog`, `practice`, `runbook`.
    pub kind: String,
    /// The target (a path or an id).
    #[serde(rename = "ref")]
    pub reference: String,
}

/// One word of a context's language: what it means inside that context.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Term {
    /// The word as the code and the people use it.
    pub term: String,
    /// What it means here (the same word may mean something else in another context).
    pub meaning: String,
}

/// How a decision picks its outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Pick {
    /// Exactly one guard holds (the default; UML decision, BPMN exclusive).
    #[default]
    One,
    /// The guards are tried in the order of `cases`; the first that holds wins (if / else if).
    First,
    /// Every guard that holds starts a path (BPMN inclusive).
    Any,
    /// The first event to happen picks the path (BPMN event-based); the guards name events.
    Race,
}

impl Pick {
    /// The word in the file.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::One => "one",
            Self::First => "first",
            Self::Any => "any",
            Self::Race => "race",
        }
    }

    /// A short badge for `outcomes` arrows, in English (`one of 3`, `first match of 3`).
    #[must_use]
    pub fn badge(self, outcomes: usize) -> String {
        match self {
            Self::One => format!("one of {outcomes}"),
            Self::First => format!("first match of {outcomes}"),
            Self::Any => format!("any of {outcomes}"),
            Self::Race => "first to happen".to_owned(),
        }
    }
}

/// What a decision tests and how it picks: the `decision:` block of an element tagged `decision`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    /// How the outcome is picked (`one` by default).
    #[serde(default)]
    pub pick: Pick,
    /// What the guards test, in a few words (UML `decisionInput`).
    #[serde(default)]
    pub on: Option<String>,
    /// The guards in the order they are tried; required for `pick: first`. Each is the `guard` of one outcome arrow.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub cases: Vec<String>,
}

/// One element: a box in the diagrams.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Element {
    /// Stable id; the file name is `<id>.yaml`.
    pub id: String,
    /// The C4 kind.
    pub kind: Kind,
    /// Display name.
    pub name: String,
    /// The element that contains this one.
    #[serde(default)]
    pub parent: Option<String>,
    /// Technology in a few words.
    #[serde(default)]
    pub tech: Option<String>,
    /// Free tags for view predicates.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub tags: Vec<String>,
    /// Where the element lives in the code.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub sources: Vec<Source>,
    /// Links to backlog items, practices, runbooks.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub links: Vec<Link>,
    /// Free text.
    #[serde(default)]
    pub description: Option<String>,
    /// `name` in other languages (`uk: "..."`); `atlas render --lang uk` picks one, else `name` is shown.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub labels: BTreeMap<String, String>,
    /// `description` in other languages.
    #[serde(default, rename = "description-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub description_labels: BTreeMap<String, String>,
    /// Flow views: the partition (swimlane) it sits in, a free name or the id of an element in the view; an element
    /// in a frame tagged `lane` (or `partition`) of a `flow` view gets the frame as its lane.
    #[serde(default)]
    pub lane: Option<String>,
    /// A small drawing in the box: the name of a drawn icon (`check`, `clock`, ...) or an emoji that has one; `none`
    /// draws nothing. A decision in a flow view shows `question` when this is not set.
    #[serde(default)]
    pub icon: Option<String>,
    /// A decision (tagged `decision`): how it picks an outcome and what it tests. Flow views show it as a badge in
    /// the tooltip; `pick: first` numbers the guards in the Mermaid export.
    #[serde(default)]
    pub decision: Option<Decision>,
    /// Flow and state views: the id of another view this step stands for (drawn with the UML call rake).
    #[serde(default)]
    pub calls: Option<String>,
    /// Failure tables (elements tagged `failure`): the stage the failure happens in; `description` is the loop back.
    #[serde(default)]
    pub at: Option<String>,
    /// Context views (an element tagged `context` is a bounded context): the words this context owns.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub glossary: Vec<Term>,
    /// Context views: the files and folders (relative to the repo root, `*` matches any run) the context owns; the
    /// drift check (`atlas query drift`) reads them, and so can an affected-gate map.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub paths: Vec<String>,
    /// Context views: the stores (files, tables) the context is the one writer of.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub stores: Vec<String>,
    /// A step with a time budget (a gate tier): its limit (`15s`, `3m`); the box shows it as its own row, so keep
    /// `name` short.
    #[serde(default)]
    pub limit: Option<Duration>,
    /// The measured time of the step; a measured time over `limit` is marked on the box.
    #[serde(default)]
    pub took: Option<Duration>,
    /// What a run of the step does, in a few words (`blocks the commit`); the box shows it as its own row.
    #[serde(default)]
    pub effect: Option<String>,
}

/// The DDD pattern of a relation between two bounded contexts. `from` is the downstream side, `to` the upstream one
/// (the side whose change breaks the other); `shared-kernel` and `partnership` are symmetric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Pattern {
    /// Both sides own one small shared model.
    SharedKernel,
    /// Two teams succeed or fail together and plan together.
    Partnership,
    /// The upstream plans for the downstream's needs.
    CustomerSupplier,
    /// The downstream takes the upstream model as it is.
    Conformist,
    /// The downstream translates the upstream model at its border.
    AnticorruptionLayer,
    /// The upstream offers a protocol for everyone.
    OpenHostService,
    /// A documented shared language (schema, file format) between the two.
    PublishedLanguage,
}

impl Pattern {
    /// Every pattern, in the order the docs list them.
    pub const ALL: [Self; 7] = [
        Self::SharedKernel,
        Self::Partnership,
        Self::CustomerSupplier,
        Self::Conformist,
        Self::AnticorruptionLayer,
        Self::OpenHostService,
        Self::PublishedLanguage,
    ];

    /// The kebab-case name used in the files.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SharedKernel => "shared-kernel",
            Self::Partnership => "partnership",
            Self::CustomerSupplier => "customer-supplier",
            Self::Conformist => "conformist",
            Self::AnticorruptionLayer => "anticorruption-layer",
            Self::OpenHostService => "open-host-service",
            Self::PublishedLanguage => "published-language",
        }
    }

    /// Whether the two sides are equals (no upstream or downstream).
    #[must_use]
    pub const fn is_symmetric(self) -> bool {
        matches!(self, Self::SharedKernel | Self::Partnership)
    }
}

/// One relation: an arrow in the diagrams.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Relation {
    /// `<from>--<verb>--<to>`; the file name is `<id>.yaml`.
    pub id: String,
    /// The calling end (an element id or `alias:id` of an import).
    pub from: String,
    /// The called end.
    pub to: String,
    /// What flows, in words.
    #[serde(default)]
    pub label: Option<String>,
    /// Protocol or technology.
    #[serde(default)]
    pub tech: Option<String>,
    /// Drawn dashed when set.
    #[serde(default, rename = "async")]
    pub is_async: bool,
    /// `label` in other languages, picked by `atlas render --lang`.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub labels: BTreeMap<String, String>,
    /// Box views: longer words about the line, shown on hover; the drawn label stays `label`.
    #[serde(default)]
    pub description: Option<String>,
    /// `description` in other languages.
    #[serde(default, rename = "description-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub description_labels: BTreeMap<String, String>,
    /// Flow and state views: the condition for taking this arrow, drawn `[guard]` after the label.
    #[serde(default)]
    pub guard: Option<String>,
    /// `guard` in other languages.
    #[serde(default, rename = "guard-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub guard_labels: BTreeMap<String, String>,
    /// State views: what happens on the way, drawn `/ action` at the end.
    #[serde(default)]
    pub action: Option<String>,
    /// `action` in other languages.
    #[serde(default, rename = "action-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub action_labels: BTreeMap<String, String>,
    /// Flow and state views: the outcome of a decision that is taken when no guard holds. Drawn with a slash near
    /// the decision, and as `[else]` when the relation has no `guard`.
    #[serde(default)]
    pub default: bool,
    /// Flow views: what sort of relation it is, in a word (`step`, `feedback`): arrows of one kind share a colour and a
    /// line pattern, named in the legend.
    #[serde(default)]
    pub kind: Option<String>,
    /// Box views: the colour of this line as `#RRGGBB` (the label's frame and the head follow it). Unset:
    /// the colour a `kind` that says how it went has (green, red, orange; the view's `kind-tones` sets it), else the
    /// usual colour of the line.
    #[serde(default)]
    pub color: Option<String>,
    /// Context views: the DDD pattern between the two contexts (`from` is downstream, `to` upstream).
    #[serde(default)]
    pub pattern: Option<Pattern>,
    /// Context views: where the coupling is in the code, in words (a `file:line` list).
    #[serde(default)]
    pub through: Option<String>,
    /// Context views: the id of the boundary smell this coupling is (a smell number or a backlog item).
    #[serde(default)]
    pub smell: Option<String>,
}

/// Whether `s` is a colour written `#RRGGBB`.
#[must_use]
pub fn is_hex_colour(s: &str) -> bool {
    s.strip_prefix('#')
        .is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// How the bends of the lines in a flow view are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LineStyle {
    /// Right angles.
    Sharp,
    /// Small arcs (the default).
    Rounded,
}

/// What a relation kind means in a flow view: it picks the colour of its arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// It went well: green.
    Good,
    /// It failed or was refused: red.
    Bad,
    /// It needs care or another try: orange.
    Warning,
    /// It means neither, whatever its word says.
    Neutral,
}

impl Tone {
    /// The word as written in a view.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Bad => "bad",
            Self::Warning => "warning",
            Self::Neutral => "neutral",
        }
    }
}

/// The largest `corner_radius` in pixels.
pub const MAX_CORNER_RADIUS: i32 = 20;

/// Layout direction of a view.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
pub enum Direction {
    /// Left to right.
    #[serde(rename = "LR")]
    Lr,
    /// Right to left.
    #[serde(rename = "RL")]
    Rl,
    /// Top to bottom.
    #[serde(rename = "TB")]
    Tb,
    /// Bottom to top.
    #[serde(rename = "BT")]
    Bt,
}

impl Direction {
    /// The two-letter code Mermaid and the files use.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lr => "LR",
            Self::Rl => "RL",
            Self::Tb => "TB",
            Self::Bt => "BT",
        }
    }
}

/// How a view is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ViewStyle {
    /// Boxes in frames with the data-bus look (C4 views).
    C4,
    /// A flowchart or UML activity diagram: steps, decisions, initial and final nodes, forks, notes, lanes.
    Flow,
    /// A UML state machine: rounded states, transitions `event [guard] / action`, frames as composite states.
    State,
    /// A DDD context map: elements tagged `context` are bounded contexts and relations carry a `pattern`; drawn as
    /// C4 with the pattern in the arrow label and the glossaries beside the picture.
    Context,
    /// One example run through the steps listed in `steps`: how long each took and its time limit.
    Timeline,
}

/// A length of time, written as `45s`, `3m`, `2h` or `1h30m`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "String")]
pub struct Duration(
    /// Seconds.
    pub u32,
);

impl TryFrom<String> for Duration {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let bad = || format!("time `{text}`: expected a form such as 45s, 3m, 2h or 1h30m");
        let (mut total, mut digits) = (0_u32, String::new());
        for c in text.chars() {
            if c.is_ascii_digit() {
                digits.push(c);
                continue;
            }
            let unit = match c {
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => return Err(bad()),
            };
            let part = digits.parse::<u32>().ok().and_then(|n| n.checked_mul(unit));
            total = part.and_then(|n| total.checked_add(n)).ok_or_else(bad)?;
            digits.clear();
        }
        if text.is_empty() || !digits.is_empty() {
            return Err(bad());
        }
        Ok(Self(total))
    }
}

/// One row of a timeline view.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TimelineStep {
    /// Actor label for a shared timeline lane.
    #[serde(default)]
    pub actor: Option<String>,
    /// The element the example passed through; its name heads the row.
    pub element: String,
    /// How long it took; leave out when not measured.
    #[serde(default)]
    pub took: Option<Duration>,
    /// The time limit of the step.
    #[serde(default)]
    pub limit: Option<Duration>,
    /// Where the numbers come from, one line.
    #[serde(default)]
    pub note: Option<String>,
}

/// A pattern of code things a view claims to cover: every match needs an element (drift check).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Cover {
    /// Which kind of source tag is covered.
    pub kind: SourceKind,
    /// A name pattern; `*` matches any run of characters.
    #[serde(rename = "match")]
    pub pattern: String,
}

/// What `wrap` accepts, for error messages.
const WRAP_FORMS: &str = "steps per row (1 or more), a shape \"W:H\" such as \"16:9\", or \"none\"";

/// How a long chain is cut into rows (`wrap:` of a view, `render --wrap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(try_from = "WrapText")]
pub enum Wrap {
    /// One row, whatever its length.
    Off,
    /// This many steps per row.
    Steps(u32),
    /// As many steps per row as brings the picture closest to this width and height.
    Shape(u32, u32),
}

impl std::str::FromStr for Wrap {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let positive = |t: &str| t.parse::<u32>().ok().filter(|&n| n > 0);
        let found = match text.split_once(':') {
            _ if text == "none" => Some(Self::Off),
            Some((w, h)) => positive(w).zip(positive(h)).map(|(w, h)| Self::Shape(w, h)),
            None => positive(text).map(Self::Steps),
        };
        found.ok_or_else(|| format!("wrap `{text}`: expected {WRAP_FORMS}"))
    }
}

/// `wrap:` as written in a file: a number or a text.
#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum WrapText {
    Number(#[schemars(range(min = 1))] u32),
    Text(String),
}

impl TryFrom<WrapText> for Wrap {
    type Error = String;

    fn try_from(value: WrapText) -> Result<Self, String> {
        match value {
            WrapText::Number(n) => n.to_string().parse(),
            WrapText::Text(t) => t.parse(),
        }
    }
}

/// One view: a query over the model.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Stable id; the file name is `<id>.yaml`.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Predicates whose matches are shown.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub include: Vec<String>,
    /// Predicates whose matches are removed again.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub exclude: Vec<String>,
    /// Layout direction.
    #[serde(default)]
    pub direction: Option<Direction>,
    /// Box views: cut a long chain into rows. A number of steps per row, or a target shape `"W:H"` (`"16:9"`).
    #[serde(default)]
    pub wrap: Option<Wrap>,
    /// Code things this view claims to show (checked by `check-tags`).
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub covers: Vec<Cover>,
    /// How the view is drawn; unset means a flowchart when a member is tagged step, decision or terminal.
    #[serde(default)]
    pub style: Option<ViewStyle>,
    /// `title` in other languages, picked by `atlas render --lang`.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub labels: BTreeMap<String, String>,
    /// Timeline views: the rows, in the order the example went through them.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub steps: Vec<TimelineStep>,
    /// Flow views: the headings of lanes that are free names (not elements), by lane name and language
    /// (`lane-labels: {"bz-api": {uk: "..."}}`).
    #[serde(default, rename = "lane-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub lane_labels: BTreeMap<String, BTreeMap<String, String>>,
    /// Flow views: what the lanes are, in a word (`Stage`, `Team`): a heading over them and their name in the legend.
    #[serde(default, rename = "lane-title")]
    pub lane_title: Option<String>,
    /// `lane-title` in other languages.
    #[serde(default, rename = "lane-title-labels")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub lane_title_labels: BTreeMap<String, String>,
    /// Flow views: what a relation kind means, by kind: it picks the colour of its arrows.
    #[serde(default, rename = "kind-tones")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub kind_tones: BTreeMap<String, Tone>,
    /// Flow views: a drawn icon (or its emoji) before a lane's heading, by lane name or element id. A lane that is
    /// an element shows that element's `icon` unless this names another.
    #[serde(default, rename = "lane-icons")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub lane_icons: BTreeMap<String, String>,
    /// Flow views: lanes in this order, by lane name or element id; the lanes not listed follow in the order the
    /// flow first uses them.
    #[serde(default, rename = "lane-order")]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub lane_order: Vec<String>,
    /// Flow and state views: draw a legend of the shapes used below the picture.
    #[serde(default)]
    pub legend: bool,
    /// Flow and state views: `sharp` or `rounded` bends (default: the workspace's, else rounded).
    #[serde(default)]
    pub line_style: Option<LineStyle>,
    /// Flow and state views: radius of a rounded bend in pixels, 0 to 20 (default: the workspace's, else 8).
    #[serde(default)]
    pub corner_radius: Option<i32>,
}

/// A position in a layout sidecar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Position {
    /// Horizontal coordinate.
    pub x: i32,
    /// Vertical coordinate.
    pub y: i32,
}

/// The sidecar of one view: coordinates only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// The view this file places.
    pub view: String,
    /// Layout engine name.
    #[serde(default)]
    pub engine: Option<String>,
    /// Element id to position; missing ids are auto-placed.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub nodes: BTreeMap<String, Position>,
}

/// One entry of `sources` in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManifestSource {
    /// `owner/name`.
    pub repo: String,
    /// Path of the repo root, relative to where the checkout is.
    pub path: String,
    /// Folder of the model inside the repo.
    pub model: String,
    /// Optional role such as `deploy`.
    #[serde(default)]
    pub role: Option<String>,
}

/// One import of a package from another repo.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Import {
    /// `owner/repo@range`.
    pub package: String,
    /// The prefix its elements are referenced with (`alias:id`).
    #[serde(rename = "as")]
    pub alias: String,
}

/// One exported package.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Export {
    /// Package name.
    pub package: String,
    /// Version.
    pub version: String,
    /// Element ids in the package.
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub elements: Vec<String>,
}

/// `atlas.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Must be [`FORMAT`].
    pub format: String,
    /// Workspace name.
    pub workspace: String,
    /// Display title.
    #[serde(default)]
    pub title: Option<String>,
    /// A first model drafted by `atlas init`; a human confirms it and removes the flag. Ignored by render.
    #[serde(default)]
    pub draft: bool,
    /// Repos and folders the model spans.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub sources: Vec<ManifestSource>,
    /// Where `check-tags` looks up a `repo` tag that no manifest source names: paths relative to the repo root. A
    /// folder matches when it holds a subfolder `<ref>`, or a file in it names the repo (a line ending in `/<ref>` or
    /// containing `/<ref>.git`); a file matches by the same line rule. Unset: `[repos, registry/shared]`; `[]` checks
    /// the manifest sources only.
    #[serde(default, rename = "repo-registry")]
    pub repo_registry: Option<Vec<String>>,
    /// Imported packages.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub imports: Vec<Import>,
    /// Exported packages.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub exports: Vec<Export>,
    /// The languages the texts are meant to exist in (`[uk, en]`); `atlas validate --strict` warns where one is missing
    /// on a drawn text. Empty: one language, nothing is checked.
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub languages: Vec<String>,
    /// The language of the plain `name`, `label`, `title` fields (the others are in `labels`); `en` when unset.
    #[serde(default, rename = "default-language")]
    pub default_language: Option<String>,
    /// Default `line_style` of the flow views.
    #[serde(default)]
    pub line_style: Option<LineStyle>,
    /// Default `corner_radius` of the flow views.
    #[serde(default)]
    pub corner_radius: Option<i32>,
}
