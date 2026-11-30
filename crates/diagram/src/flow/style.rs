//! The palette: what each drawn part is (`Role`), its colours in the light and the dark theme, and the media query
//! that repaints the picture in dark mode.
//!
//! Only `super::draw` writes these attributes out; the layout never reads them.

use std::fmt::Write as _;

use super::Theme;

/// What a drawn part is, for its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    Bg,
    Ink,
    Muted,
    Arrow,
    Head,
    Halo,
    Step,
    Decision,
    Terminal,
    State,
    Note,
    Solid,
    Ring,
    LaneHead,
    LaneBody,
    Composite,
    Legend,
}

const ROLES: [Role; 17] = [
    Role::Bg,
    Role::Ink,
    Role::Muted,
    Role::Arrow,
    Role::Head,
    Role::Halo,
    Role::Step,
    Role::Decision,
    Role::Terminal,
    Role::State,
    Role::Note,
    Role::Solid,
    Role::Ring,
    Role::LaneHead,
    Role::LaneBody,
    Role::Composite,
    Role::Legend,
];

impl Role {
    const fn class(self) -> &'static str {
        match self {
            Self::Bg => "f-bg",
            Self::Ink => "f-ink",
            Self::Muted => "f-muted",
            Self::Arrow => "f-arrow",
            Self::Head => "f-head",
            Self::Halo => "f-halo",
            Self::Step => "f-step",
            Self::Decision => "f-decision",
            Self::Terminal => "f-terminal",
            Self::State => "f-state",
            Self::Note => "f-note",
            Self::Solid => "f-solid",
            Self::Ring => "f-ring",
            Self::LaneHead => "f-lanehead",
            Self::LaneBody => "f-lanebody",
            Self::Composite => "f-composite",
            Self::Legend => "f-legend",
        }
    }

    /// Fill and stroke in the light or dark palette. Text on every fill keeps a contrast of at least 7:1.
    pub(super) const fn colours(self, dark: bool) -> (Option<&'static str>, Option<&'static str>) {
        match (self, dark) {
            (Self::Bg, false) => (Some("#FFFFFF"), None),
            (Self::Bg, true) => (Some("#0F141A"), None),
            // The halo is text in the page colour with a stroke of the same colour: the dark rule must repaint both,
            // or a light stroke stays behind the letters on a dark page.
            (Self::Halo, false) => (Some("#FFFFFF"), Some("#FFFFFF")),
            (Self::Halo, true) => (Some("#0F141A"), Some("#0F141A")),
            (Self::Ink, false) => (Some("#1A202C"), None),
            (Self::Ink, true) => (Some("#E6EDF3"), None),
            (Self::Muted | Self::Head, false) => (Some("#4A5568"), None),
            (Self::Muted | Self::Head, true) => (Some("#A9B4C2"), None),
            (Self::Arrow, false) => (None, Some("#4A5568")),
            (Self::Arrow, true) => (None, Some("#A9B4C2")),
            (Self::Step, false) => (Some("#EAF1FB"), Some("#3B6FB6")),
            (Self::Step, true) => (Some("#16263B"), Some("#7DA9E8")),
            (Self::Decision, false) => (Some("#FFF3D1"), Some("#B7791F")),
            (Self::Decision, true) => (Some("#33270C"), Some("#E2B04A")),
            (Self::Terminal, false) => (Some("#E1F3E5"), Some("#2F855A")),
            (Self::Terminal, true) => (Some("#11291B"), Some("#5FBF85")),
            (Self::State, false) => (Some("#F1EBFB"), Some("#6B46C1")),
            (Self::State, true) => (Some("#231B38"), Some("#A88BEB")),
            (Self::Note, false) => (Some("#FFFBE6"), Some("#8A8A70")),
            (Self::Note, true) => (Some("#29261A"), Some("#A3A08A")),
            (Self::Solid, false) => (Some("#1A202C"), Some("#1A202C")),
            (Self::Solid, true) => (Some("#E6EDF3"), Some("#E6EDF3")),
            (Self::Ring, false) => (Some("#FFFFFF"), Some("#1A202C")),
            (Self::Ring, true) => (Some("#0F141A"), Some("#E6EDF3")),
            (Self::LaneHead, false) => (Some("#EEF1F5"), Some("#A0AEC0")),
            (Self::LaneHead, true) => (Some("#1B222C"), Some("#4A5568")),
            (Self::LaneBody, false) => (Some("#FFFFFF"), Some("#A0AEC0")),
            (Self::LaneBody | Self::Legend, true) => (Some("#0F141A"), Some("#4A5568")),
            (Self::Composite, false) => (Some("#FBF9FF"), Some("#6B46C1")),
            (Self::Composite, true) => (Some("#17132A"), Some("#A88BEB")),
            (Self::Legend, false) => (Some("#FFFFFF"), Some("#CBD5E0")),
        }
    }
}

/// Attributes for one role: a class (so the dark media query can repaint it) and the base colours.
pub(super) fn paint(role: Role, theme: Theme) -> String {
    let (fill, stroke) = role.colours(theme == Theme::Dark);
    let mut out = format!(r#" class="{}""#, role.class());
    if let Some(f) = fill {
        put!(out, r#" fill="{f}""#);
    }
    if let Some(s) = stroke {
        put!(out, r#" stroke="{s}""#);
    }
    out
}

/// [`paint`] for a line drawn in a filled role's colours: the stroke only, `fill:none` inline so that neither a
/// second `fill` attribute nor the dark media query's class rule fills it.
pub(super) fn line_paint(role: Role, theme: Theme) -> String {
    let (_, stroke) = role.colours(theme == Theme::Dark);
    let mut out = format!(r#" class="{}" style="fill:none""#, role.class());
    if let Some(s) = stroke {
        put!(out, r#" stroke="{s}""#);
    }
    out
}

pub(super) fn dark_style() -> String {
    let mut css = String::from("<style>@media (prefers-color-scheme: dark){");
    for role in ROLES {
        let (fill, stroke) = role.colours(true);
        put!(css, ".{}{{", role.class());
        if let Some(f) = fill {
            put!(css, "fill:{f};");
        }
        if let Some(s) = stroke {
            put!(css, "stroke:{s};");
        }
        css.push('}');
    }
    css.push_str("}</style>");
    css
}
