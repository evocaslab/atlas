//! Sources whose lines meet in a finished layout and whose colours look alike.
//!
//! Two sources meet when their lines cross or run side by side. The lines of a source are its trunk and the flow lines
//! in its colour that leave a box fed by it alone.

use std::fmt;

use super::cross::{Owner, trunk_runs};
use super::{Layout, origin_divisions};
use crate::colour::{self, ALIKE, Vision};
use crate::model::Model;
use crate::svg::MARKERS;

/// How much a clash matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClashLevel {
    /// The colours look alike to normal sight, or nothing but colour tells the two apart.
    Warning,
    /// The colours look alike only with a colour-vision deficiency, and the marker shapes differ.
    Note,
}

/// Two sources whose lines meet in colours that look alike.
#[derive(Debug, Clone, PartialEq)]
pub struct ColourClash {
    /// Warning or note.
    pub level: ClashLevel,
    /// Id of the first source.
    pub first: String,
    /// Id of the second source.
    pub second: String,
    /// The smallest `OKLab` distance over all the visions.
    pub distance: f64,
    /// The vision with that distance.
    pub vision: Vision,
}

impl fmt::Display for ColourClash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "sources {} and {} meet in colours that look alike: OKLab distance {:.3} (under {ALIKE:.2}) with {}",
            self.first,
            self.second,
            self.distance,
            self.vision.name()
        )
    }
}

/// The lines of one source.
struct Drawn<'a> {
    id: &'a str,
    colour: &'a str,
    mark: usize,
    lines: Owner,
}

fn drawn<'a>(model: &Model, layout: &'a Layout) -> Vec<Drawn<'a>> {
    layout
        .trunks
        .iter()
        .map(|t| {
            let mut lines = trunk_runs(t);
            for e in layout.edges.iter().filter(|e| e.color == t.color) {
                let (divisions, unknown) = origin_divisions(model, &e.from);
                if !unknown && divisions == [t.id.as_str()] {
                    lines.polyline(&e.points);
                }
            }
            Drawn {
                id: &t.id,
                colour: &t.color,
                mark: t.mark % MARKERS,
                lines,
            }
        })
        .collect()
}

fn judge(a: &Drawn<'_>, b: &Drawn<'_>) -> Option<ColourClash> {
    let mut worst: Option<(f64, Vision)> = None;
    let mut plain = false;
    for vision in Vision::ALL {
        let d = colour::distance(a.colour, b.colour, vision)?;
        plain |= vision == Vision::Normal && d < ALIKE;
        if worst.is_none_or(|w| d < w.0) {
            worst = Some((d, vision));
        }
    }
    let (distance, vision) = worst.filter(|w| w.0 < ALIKE)?;
    Some(ColourClash {
        level: if plain || a.mark == b.mark {
            ClashLevel::Warning
        } else {
            ClashLevel::Note
        },
        first: a.id.to_owned(),
        second: b.id.to_owned(),
        distance,
        vision,
    })
}

/// The pairs of sources in `layout` (of `model`) whose lines meet in colours that look alike, one entry per pair, in
/// source order.
#[must_use]
pub fn colour_clashes(model: &Model, layout: &Layout) -> Vec<ColourClash> {
    let sources = drawn(model, layout);
    sources
        .iter()
        .enumerate()
        .flat_map(|(i, a)| sources.iter().skip(i + 1).map(move |b| (a, b)))
        .filter(|(a, b)| a.lines.meets(&b.lines))
        .filter_map(|(a, b)| judge(a, b))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Density, Orientation, layout_in};
    use crate::model::FULL_VIEW;

    /// Two sources that each feed both boxes, so their lines have to cross.
    fn model(first: &str, second: &str) -> Model {
        Model::parse(&format!(
            r#"title: "Library"
nodes:
  - id: loans
    kind: source
    label: "Loans"
    color: "{first}"
  - id: stock
    kind: source
    label: "Stock"
    color: "{second}"
  - id: desk
    kind: program
    label: "Desk"
    role: collector
    sources: [loans, stock]
  - id: shelf
    kind: program
    label: "Shelf"
    role: collector
    sources: [loans, stock]
"#
        ))
        .expect("the model parses")
    }

    fn clashes(first: &str, second: &str, orientation: Orientation) -> Vec<ColourClash> {
        let model = model(first, second);
        let placed =
            layout_in(&model, FULL_VIEW, Density::Normal, orientation).expect("the layout is made");
        colour_clashes(&model, &placed)
    }

    #[test]
    fn crossing_sources_in_near_equal_colours_get_a_warning() {
        for orientation in [
            Orientation::Columns,
            Orientation::Bands,
            Orientation::Layers,
        ] {
            let got = clashes("#0072B2", "#0A76B4", orientation);
            assert_eq!(got.len(), 1, "{orientation:?}: {got:?}");
            assert_eq!(got[0].level, ClashLevel::Warning);
            let line = got[0].to_string();
            assert!(
                line.starts_with("sources loans and stock meet in colours that look alike"),
                "{line}"
            );
        }
    }

    #[test]
    fn okabe_ito_blue_and_orange_get_nothing() {
        for orientation in [
            Orientation::Columns,
            Orientation::Bands,
            Orientation::Layers,
        ] {
            assert_eq!(clashes("#0072B2", "#E69F00", orientation), []);
        }
    }

    #[test]
    fn colours_alike_only_to_the_colour_blind_get_a_note_when_markers_differ() {
        let got = clashes("#C0392B", "#6E7000", Orientation::Columns);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].level, ClashLevel::Note);
        assert_ne!(got[0].vision, Vision::Normal);
    }
}
