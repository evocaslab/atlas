//! `color: auto`: the colours of the sources that leave theirs to the renderer.
//!
//! The choice is made once, when the model is read, so the model carries plain colours from then on: every view, the
//! page and the wasm build draw what the command line draws. Two sources conflict when their lines meet in any view,
//! orientation or density of the whole model ([`super::colour_clashes`] judges the same meetings). Colours written in
//! the model are kept. The rest go by `DSatur` (the source whose neighbours use the most colours first, ties by file
//! order), backtracking for an assignment with no look-alike conflict (greedy when none is found), then by moves that
//! raise the smallest distance between conflicting sources.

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

/// How many colourings of one source the search for a clear assignment tries before it gives up.
const SEARCH_STEPS: u32 = 10_000;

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
    let mut steps = SEARCH_STEPS;
    if !clear(&mut colours, &free, &pairs, &mut steps) {
        greedy(&mut colours, &free, &pairs);
    }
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

/// The source to colour next: the one whose neighbours use the most colours, ties by file order; then the rest.
fn split_next(
    colours: &[Option<String>],
    left: &[usize],
    pairs: &Pairs,
) -> Option<(usize, Vec<usize>)> {
    let saturation = |i: usize| {
        neighbours(pairs, i)
            .filter_map(|n| colours.get(n).and_then(Option::as_deref))
            .collect::<BTreeSet<_>>()
            .len()
    };
    let next = left
        .iter()
        .copied()
        .max_by(|&a, &b| saturation(a).cmp(&saturation(b)).then(b.cmp(&a)))?;
    Some((next, left.iter().copied().filter(|&i| i != next).collect()))
}

fn paint(colours: &mut [Option<String>], at: usize, colour: Option<&str>) {
    if let Some(slot) = colours.get_mut(at) {
        *slot = colour.map(str::to_owned);
    }
}

/// `DSatur` with backtracking: true once every source in `left` has a colour that looks like none of its neighbours'.
/// Otherwise, or after `steps` sources tried, the colours are as they were. Without a dead end this is plain `DSatur`.
fn clear(colours: &mut [Option<String>], left: &[usize], pairs: &Pairs, steps: &mut u32) -> bool {
    let Some((next, rest)) = split_next(colours, left, pairs) else {
        return true;
    };
    for (safe, candidate) in candidates(colours, next, pairs) {
        if !safe || *steps == 0 {
            break;
        }
        *steps -= 1;
        paint(colours, next, Some(candidate));
        if clear(colours, &rest, pairs, steps) {
            return true;
        }
        paint(colours, next, None);
    }
    false
}

/// Plain `DSatur`: a look-alike colour where there is no other.
fn greedy(colours: &mut [Option<String>], free: &[usize], pairs: &Pairs) {
    let mut left = free.to_vec();
    while let Some((next, rest)) = split_next(colours, &left, pairs) {
        let chosen = candidates(colours, next, pairs).first().map(|&(_, c)| c);
        paint(colours, next, chosen);
        left = rest;
    }
}

/// The palette for one source, best first, each with whether it looks like no neighbour's colour: those first, among
/// them unused ones, then the furthest from the neighbours, then palette order.
fn candidates(colours: &[Option<String>], of: usize, pairs: &Pairs) -> Vec<(bool, &'static str)> {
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
    let mut ranked: Vec<(bool, usize, f64, &'static str)> = PALETTE
        .into_iter()
        .map(|c| {
            let distance = near(c);
            (distance >= colour::ALIKE, count_of(c), distance, c)
        })
        .collect();
    // A stable sort: equal ones keep the palette order.
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(b.2.total_cmp(&a.2)));
    ranked.into_iter().map(|r| (r.0, r.3)).collect()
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
