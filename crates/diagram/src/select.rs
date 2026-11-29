//! Leave parts of a model out of one rendering: `--hide <group id | node id | source id | tag>`.

use std::collections::BTreeSet;

use crate::RenderError;
use crate::model::Model;

/// Ids of a group and every container inside it.
fn group_tree(model: &Model, root: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::from([root.to_owned()]);
    loop {
        let before = set.len();
        for g in &model.groups {
            if g.parent.as_ref().is_some_and(|p| set.contains(p)) {
                set.insert(g.id.clone());
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

/// A copy of the model without what `hide` names; lines to hidden boxes go with them.
///
/// A token is a container id (its boxes and the containers inside it), a box id, a source id, or a tag (everything
/// that carries it). The model should be validated before this: the result may leave a box with no feeder, which is
/// fine for a picture.
///
/// # Errors
///
/// Returns [`RenderError::UnknownHide`] for a token that matches nothing.
pub fn hide(model: &Model, hide: &[String]) -> Result<Model, RenderError> {
    let mut out = model.clone();
    for token in hide {
        let groups = group_tree(&out, token);
        let tagged = |tags: &[String]| tags.iter().any(|t| t == token);
        let known = out.groups.iter().any(|g| &g.id == token || tagged(&g.tags))
            || out.nodes.iter().any(|n| &n.id == token || tagged(&n.tags))
            || out
                .divisions
                .iter()
                .any(|d| &d.id == token || tagged(&d.tags));
        if !known {
            return Err(RenderError::UnknownHide(token.clone()));
        }
        // Containers named by id or tag, with everything inside them.
        let mut gone: BTreeSet<String> = out
            .groups
            .iter()
            .filter(|g| tagged(&g.tags))
            .flat_map(|g| group_tree(&out, &g.id))
            .collect();
        if out.groups.iter().any(|g| &g.id == token) {
            gone.extend(groups);
        }
        let in_gone = |g: &Option<String>| g.as_ref().is_some_and(|g| gone.contains(g));
        let hidden_nodes: BTreeSet<String> = out
            .nodes
            .iter()
            .filter(|n| &n.id == token || tagged(&n.tags) || in_gone(&n.group))
            .map(|n| n.id.clone())
            .collect();
        out.nodes.retain(|n| !hidden_nodes.contains(&n.id));
        out.divisions
            .retain(|d| !(&d.id == token || tagged(&d.tags) || in_gone(&d.group)));
        out.edges
            .retain(|e| !hidden_nodes.contains(&e.from) && !hidden_nodes.contains(&e.to));
        for n in &mut out.nodes {
            n.sources
                .retain(|s| out.divisions.iter().any(|d| &d.id == s));
        }
    }
    Ok(out)
}
