//! `color: auto`: the colours of the sources that leave theirs to the renderer.
//!
//! The choice is made once, when the model is read, so the model carries plain colours from then on: every view, the
//! page and the wasm build draw what the command line draws. Two sources conflict when their lines meet in any view,
//! orientation or density of the whole model ([`super::colour_clashes`] judges the same meetings). Colours written in
//! the model are kept. The rest go by `DSatur` (the source whose neighbours use the most colours first, ties by file
//! order), then by moves that raise the smallest distance between conflicting sources.

use std::collections::BTreeSet;

use super::clash::meetings;
use super::{Density, Orientation, layout_in};
use crate::colour;
use crate::model::{FULL_VIEW, Model};
use crate::validate::validate;

/// The colours `color: auto` picks from, in this order. Each keeps 3:1 contrast on the light and on the dark page; six
/// of them stay apart under every vision, the last two look like one of those six to some.
pub const PALETTE: [&str; 8] = [
    "#3763AD", "#F75E13", "#C10B70", "#1896FC", "#8B1DF5", "#BE817C", "#8F592A", "#8A87C4",
];

/// Indices of two sources whose lines meet, the lower one first.
type Pairs = BTreeSet<(usize, usize)>;

/// Give every source named in `model.auto_colours` a colour from [`PALETTE`]; the others keep theirs.
pub fn assign(model: &mut Model) {
    let free: Vec<usize> = model
        .divisions
        .iter()
        .enumerate()
        .filter(|(_, d)| model.auto_colours.contains(&d.id))
        .map(|(i, _)| i)
        .collect();
    if free.is_empty() {
        return;
    }
    let pairs = conflicts(model, &free);
    let mut colours: Vec<Option<String>> = model
        .divisions
        .iter()
        .enumerate()
        .map(|(i, d)| (!free.contains(&i)).then(|| d.color.clone()))
        .collect();
    dsatur(&mut colours, &free, &pairs);
    improve(&mut colours, &free, &pairs);
    for (division, colour) in model.divisions.iter_mut().zip(colours) {
        if let Some(colour) = colour {
            division.color = colour;
        }
    }
}

/// The pairs of sources whose lines meet in some picture of the whole model. A model with problems has none: it is not
/// drawn, and `validate` names what is wrong.
fn conflicts(model: &Model, free: &[usize]) -> Pairs {
    // Lines are told apart by their colour, so each free source stands in with one of its own.
    let mut stand_in = model.clone();
    for &i in free {
        if let Some(d) = stand_in.divisions.get_mut(i) {
            d.color = format!("#0000{i:02X}");
        }
    }
    let mut pairs = Pairs::new();
    if !validate(&stand_in).is_empty() {
        return pairs;
    }
    let views = std::iter::once(FULL_VIEW).chain(stand_in.views.iter().map(|v| v.id.as_str()));
    let position = |id: &str| stand_in.divisions.iter().position(|d| d.id == id);
    for view in views {
        for orientation in [
            Orientation::Columns,
            Orientation::Bands,
            Orientation::Layers,
        ] {
            for density in [Density::Normal, Density::Compact] {
                let Ok(placed) = layout_in(&stand_in, view, density, orientation) else {
                    continue;
                };
                for (a, b) in meetings(&stand_in, &placed) {
                    if let (Some(a), Some(b)) = (position(&a), position(&b)) {
                        pairs.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
    }
    pairs
}

fn neighbours(pairs: &Pairs, of: usize) -> impl Iterator<Item = usize> + '_ {
    pairs.iter().filter_map(move |&(a, b)| {
        if a == of {
            Some(b)
        } else if b == of {
            Some(a)
        } else {
            None
        }
    })
}

/// How far apart two colours stay for the vision that confuses them most; a text that is not a colour is far from all.
fn apart(a: &str, b: &str) -> f64 {
    colour::closest(a, b).map_or(f64::INFINITY, |(d, _)| d)
}

fn dsatur(colours: &mut [Option<String>], free: &[usize], pairs: &Pairs) {
    let mut left = free.to_vec();
    while !left.is_empty() {
        let saturation = |i: usize| {
            neighbours(pairs, i)
                .filter_map(|n| colours.get(n).and_then(Option::as_deref))
                .collect::<BTreeSet<_>>()
                .len()
        };
        let Some(next) = left
            .iter()
            .copied()
            .max_by(|&a, &b| saturation(a).cmp(&saturation(b)).then(b.cmp(&a)))
        else {
            return;
        };
        left.retain(|&i| i != next);
        let chosen = best_colour(colours, next, pairs);
        if let Some(slot) = colours.get_mut(next) {
            *slot = Some(chosen.to_owned());
        }
    }
}

/// A colour that does not look like a neighbour's; among those an unused one, then the one furthest from the
/// neighbours, then palette order.
fn best_colour(colours: &[Option<String>], of: usize, pairs: &Pairs) -> &'static str {
    let near = |candidate: &str| {
        neighbours(pairs, of)
            .filter_map(|n| colours.get(n).and_then(Option::as_deref))
            .map(|c| apart(candidate, c))
            .fold(f64::INFINITY, f64::min)
    };
    let count_of = |candidate: &str| {
        colours
            .iter()
            .flatten()
            .filter(|c| c.eq_ignore_ascii_case(candidate))
            .count()
    };
    let rank = |candidate: &str| (near(candidate) >= colour::ALIKE, count_of(candidate));
    let mut best = (PALETTE[0], rank(PALETTE[0]), near(PALETTE[0]));
    for candidate in PALETTE.into_iter().skip(1) {
        let (safe, taken) = rank(candidate);
        let distance = near(candidate);
        let (best_safe, fewest) = best.1;
        let better = safe
            .cmp(&best_safe)
            .then(fewest.cmp(&taken))
            .then(distance.total_cmp(&best.2))
            .is_gt();
        if better {
            best = (candidate, (safe, taken), distance);
        }
    }
    best.0
}

/// The distances of all conflicting pairs, smallest first: the larger list in this order is the better picture.
fn score(colours: &[Option<String>], pairs: &Pairs) -> Vec<f64> {
    let colour_at = |i: usize| colours.get(i).and_then(Option::as_deref);
    let mut distances: Vec<f64> = pairs
        .iter()
        .filter_map(|&(a, b)| Some(apart(colour_at(a)?, colour_at(b)?)))
        .collect();
    distances.sort_by(f64::total_cmp);
    distances
}

fn higher(a: &[f64], b: &[f64]) -> bool {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.total_cmp(y))
        .find(|o| o.is_ne())
        .is_some_and(std::cmp::Ordering::is_gt)
}

/// Swap two free colours, or move one free source to a colour nobody uses, while that raises the score. Each step
/// raises it strictly, so the loop ends.
fn improve(colours: &mut Vec<Option<String>>, free: &[usize], pairs: &Pairs) {
    let mut current = score(colours, pairs);
    loop {
        let swaps = free.iter().enumerate().flat_map(|(n, &a)| {
            free.iter().skip(n + 1).map({
                let colours = &*colours;
                move |&b| {
                    let mut next = colours.clone();
                    next.swap(a, b);
                    next
                }
            })
        });
        let moves = free.iter().flat_map(|&i| {
            PALETTE
                .into_iter()
                .filter(|p| !colours.iter().flatten().any(|c| c.eq_ignore_ascii_case(p)))
                .map({
                    let colours = &*colours;
                    move |p| {
                        let mut next = colours.clone();
                        if let Some(slot) = next.get_mut(i) {
                            *slot = Some(p.to_owned());
                        }
                        next
                    }
                })
        });
        let Some((next, better)) = swaps.chain(moves).find_map(|next| {
            let s = score(&next, pairs);
            higher(&s, &current).then_some((next, s))
        }) else {
            return;
        };
        *colours = next;
        current = better;
    }
}
