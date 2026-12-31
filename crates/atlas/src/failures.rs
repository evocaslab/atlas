//! A "When a stage fails" table in a workflow page, written from the workflow model: elements tagged
//! `failure` give one row each (`at` = where, `name` = the failure, `description` = the loop back), in id order. The
//! page keeps its prose; the table sits between `<!-- atlas:failures begin -->` and `<!-- atlas:failures end -->`.

use std::fmt::Write as _;

use crate::load::{Code, Finding, Workspace};

/// The tag that makes an element a row of the failure table.
pub const FAILURE_TAG: &str = "failure";

const BEGIN: &str = "<!-- atlas:failures begin -->";
const END: &str = "<!-- atlas:failures end -->";

fn cell(text: &str) -> String {
    text.trim().replace('|', "\\|").replace('\n', " ")
}

/// The Markdown table: Where, Failure, Loop.
#[must_use]
pub fn table(ws: &Workspace) -> String {
    let mut rows: Vec<_> = ws
        .elements
        .iter()
        .map(|d| &d.value)
        .filter(|e| e.tags.iter().any(|t| t == FAILURE_TAG))
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = String::from("| Where | Failure | Loop |\n| --- | --- | --- |\n");
    for e in rows {
        writeln!(
            out,
            "| {} | {} | {} |",
            cell(e.at.as_deref().unwrap_or("any")),
            cell(&e.name),
            cell(e.description.as_deref().unwrap_or(""))
        )
        .unwrap_or_default();
    }
    out
}

/// Replace the block between the markers with the model's table.
///
/// # Errors
///
/// A message naming the missing or misplaced marker.
pub fn write_doc(ws: &Workspace, text: &str) -> Result<String, String> {
    let b = text.find(BEGIN).ok_or_else(|| {
        format!("marker `{BEGIN}` is missing; add the begin and end markers where the table goes")
    })?;
    let e = text
        .find(END)
        .filter(|&e| e > b)
        .ok_or_else(|| format!("marker `{END}` is missing or before its begin marker"))?;
    let (head, _) = text.split_at_checked(b).unwrap_or_default();
    let (_, tail) = text.split_at_checked(e).unwrap_or_default();
    Ok(format!("{head}{BEGIN}\n\n{}\n{tail}", table(ws).trim_end()))
}

/// Check that the block of `text` equals the model's table.
#[must_use]
pub fn check_doc(ws: &Workspace, file: &str, text: &str) -> Vec<Finding> {
    match write_doc(ws, text) {
        Err(message) => vec![Finding::error(Code::StalePage, file, message)],
        Ok(fresh) if fresh == text => Vec::new(),
        Ok(_) => vec![Finding::error(
            Code::StalePage,
            file,
            "the failure table differs from the model; run `evocaslab-atlas failures <workspace> --page <file> --write` and commit the result",
        )],
    }
}
