//! The one script and style of an interactive SVG: path highlight, pin, keyboard and the flow's step-through button.
//!
//! Every view kind that Atlas draws as SVG (flowcharts and state machines from [`crate::flow`], C4 views from
//! [`crate::svg`]) embeds the same `<style>` and `<script>`. The script reads the markup the renderers already emit
//! (`class="node"` with `data-id`, `class="edge"` and `class="trunk"` with `data-from` and `data-to`, or the `atlas-*`
//! hooks of a flow), adds its classes at run time and loads nothing from the network, so the picture without the
//! script is the plain one and a page under a strict CSP only needs `script-src` for inline scripts.

use std::sync::LazyLock;

/// The rules: dimming, the three strengths of highlight, the pinned box, the focus ring, print and reduced motion.
pub const STYLE: &str = include_str!("flow/interactive.css");

/// The script: hover and focus preview, click or Enter to pin, arrow keys, Escape, and the flow's step button.
pub const SCRIPT: &str = include_str!("flow/interactive.js");

/// How [`SCRIPT`] starts: it takes the SVG that holds it.
const OWN_SVG: &str = "(function () {\n  var sc = document.currentScript;\n  var svg = sc && sc.ownerSVGElement;\n  if (!svg || svg.__atlas) return;\n";
/// How a page-mode run starts instead: every marked SVG of the page that is not started yet.
const EVERY_SVG: &str = "Array.prototype.forEach.call(document.querySelectorAll(\"svg[data-atlas]\"), function (svg) {\n  if (svg.__atlas) return;\n";

/// [`SCRIPT`] for a page that holds several SVGs: one copy, placed after them, starts each `svg[data-atlas]` on its
/// own, so they do not light each other. The page also needs one copy of [`STYLE`].
pub static PAGE_SCRIPT: LazyLock<String> = LazyLock::new(|| {
    let body = SCRIPT.replacen(OWN_SVG, EVERY_SVG, 1);
    match body.trim_end().strip_suffix("})();") {
        Some(open) => format!("{open}}});\n"),
        None => body,
    }
});

/// The `<style>` and `<script>` elements, ready to go in front of a closing `</svg>`.
#[must_use]
pub fn elements() -> String {
    format!("<style>{STYLE}</style><script><![CDATA[{SCRIPT}]]></script>")
}

/// `svg` (the text of one standalone SVG document) with the style and script added before its closing tag; the
/// text is returned unchanged when it has no closing tag.
#[must_use]
pub fn embed(svg: &str) -> String {
    match svg.rfind("</svg>").and_then(|at| svg.split_at_checked(at)) {
        Some((head, tail)) => format!("{head}{}{tail}", elements()),
        None => svg.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_stays_small_and_offline() {
        // 24 KB: it grew from 12 with the hint line and its two languages, then from 14 with the control bar (eight
        // buttons, step readout, speed, loop, reset; both languages), then to 32 KB with the grouped bar (tooltips with
        // their keys, the step counter, words on wide screens, the phone-width rebuild); every SVG carries a copy.
        assert!(SCRIPT.len() < 32 * 1024, "{} bytes", SCRIPT.len());
        for banned in [
            "http://",
            "https://",
            "fetch(",
            "XMLHttpRequest",
            "eval(",
            "new Function",
            "import(",
        ] {
            assert!(!SCRIPT.contains(banned), "{banned}");
            assert!(!STYLE.contains(banned), "{banned}");
        }
        assert!(!SCRIPT.contains("]]>"), "would end the CDATA section");
    }

    #[test]
    fn the_script_covers_the_interaction_contract() {
        for want in [
            "mouseover",
            "focusin",
            "click",
            "Escape",
            "Enter",
            "ArrowRight",
            "ArrowLeft",
            "ArrowUp",
            "ArrowDown",
            "aria-pressed",
            "prefers-reduced-motion",
            "g.node",
            "g.edge",
            "g.trunk",
            "data-source",
            "atlas-bar",
            "atlas-btn",
            "sessionStorage",
            "Керування діаграмою",
            "Diagram controls",
            "role: \"slider\"",
            "aria-valuenow",
            "aria-valuetext",
            "Home",
            "End",
            "pointerdown",
            "Перейти до кроку",
            "Jump to step",
            "aria-keyshortcuts",
            "atlas-tip",
            "atlas-sep",
            "ResizeObserver",
            "Крок {k} з {m}",
            "Step {k} of {m}",
            "0,5×",
            "Пробіл",
            "Рух ліній",
            "Moving lines",
            // The controls start as one button, and the background grows with the picture.
            "aria-expanded",
            "function paint()",
        ] {
            assert!(SCRIPT.contains(want), "script lacks {want}");
        }
    }

    #[test]
    fn the_script_reads_a_trunk_with_several_targets_as_several_boxes() {
        // `svg::trunk` writes `data-to="a b"`; used as one id it names no box.
        assert!(SCRIPT.contains(r#"(e.getAttribute("data-to") || "").split(/\s+/)"#));
    }

    #[test]
    fn the_style_dims_paints_the_path_and_respects_print_and_motion() {
        for want in [
            "atlas-dim",
            "atlas-path",
            "atlas-pinned",
            "atlas-sel",
            "atlas-seen",
            "atlas-on",
            "--atlas-hl",
            "--atlas-up",
            "atlas-down",
            "atlas-hint",
            "atlas-flow",
            "focus-visible",
            "prefers-reduced-motion:no-preference",
            "atlas-go",
            ".atlas-btn",
            ".atlas-jump",
            "atlas-thumb",
            ".atlas-main",
            ".atlas-tip",
            ".atlas-sep",
            "--atlas-on-hl",
            "@media print",
        ] {
            assert!(STYLE.contains(want), "style lacks {want}");
        }
        // Motion only under no-preference: the transition is never set outside that query.
        let outside = STYLE.replace(
            "@media (prefers-reduced-motion:no-preference){svg.atlas-i .atlas-node,svg.atlas-i .atlas-edge,svg.atlas-i .atlas-label{transition:opacity .18s}}",
            "",
        );
        assert!(!outside.contains("transition"));
    }

    #[test]
    fn the_page_script_starts_every_marked_svg_and_keeps_the_body() {
        let page = PAGE_SCRIPT.as_str();
        assert!(SCRIPT.contains(OWN_SVG), "the head the page mode replaces");
        assert!(page.contains(EVERY_SVG) && !page.contains("currentScript"));
        assert!(
            page.ends_with("  });\n});\n"),
            "closes the loop, calls nothing"
        );
        assert!(page.len() < SCRIPT.len() + 128);
    }

    #[test]
    fn embed_goes_in_front_of_the_closing_tag_and_leaves_the_rest() {
        let out = embed("<svg><g/></svg>\n");
        assert!(out.starts_with("<svg><g/><style>") && out.ends_with("</script></svg>\n"));
        assert_eq!(embed("no svg here"), "no svg here");
    }
}
