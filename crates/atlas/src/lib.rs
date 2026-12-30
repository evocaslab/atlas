//! Atlas: an architecture model kept as files (format `atlas/0`), with checks and exports.
//!
//! - [`model`]: the file shapes.
//! - [`load`]: read a workspace folder into a [`load::Workspace`]; [`load::Finding`] is what every check reports.
//! - [`validate`]: ids, references, duplicates, views, layout sidecars, imports.
//! - [`tags`]: source tags against the real repo, and drift both ways.
//! - [`query`]: view predicates.
//! - [`init`]: draft a first model of a repo.
//! - [`agent`]: `query` and `summary` answers for agents; [`diff`]: the model between two git revisions.
//! - [`export`]: Mermaid and `LikeC4` text; [`render`]: one view drawn by `evocaslab-atlas-diagram` (SVG or the interactive page).
//!
//! The format is described in `docs/format.md` of the atlas repository.

pub mod agent;
pub mod cli;
pub mod context;
pub mod diff;
pub mod drift;
pub mod embed;
pub mod export;
pub mod failures;
pub mod init;
pub mod load;
pub mod model;
pub mod query;
pub mod render;
mod save;
pub mod schema;
pub mod tags;
mod timeline;
pub mod validate;
pub mod walk;
