#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Accessibility rules of a rendered HTML page that need no browser.

Usage: scripts/page_a11y.py <page.html>...   one line per finding, exit 1 when there is one

It reads the static HTML: page language, title, <main> and <h1>, unique ids, aria references that exist, a name in words
for every control and every dialog, region or toolbar, focus styles with an outline, and a reduced-motion rule. It does not see what the page's
script changes later, colour contrast or the focus order. Standard library only.
"""

from __future__ import annotations

import re
import sys
from collections import Counter
from html.parser import HTMLParser
from pathlib import Path

VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}
CONTROLS = {"button", "input", "select", "textarea"}
NAMED_ROLES = {"dialog", "region", "toolbar"}
REFERENCES = ("aria-controls", "aria-describedby", "aria-labelledby")


class Element:
    """One element with its children: elements and texts, in order."""

    def __init__(self, tag: str, attrs: dict[str, str], parent: Element | None) -> None:
        self.tag = tag
        self.attrs = attrs
        self.parent = parent
        self.children: list[Element | str] = []

    def walk(self) -> list[Element]:
        """Every element below this one, in document order."""
        found: list[Element] = []
        for child in self.children:
            if isinstance(child, Element):
                found += [child, *child.walk()]
        return found

    def text(self) -> str:
        """What a screen reader takes from the content: no hidden part, no script, no value of a nested control."""
        if self.tag in {"script", "style", "select", "textarea"} or "hidden" in self.attrs:
            return ""
        if self.attrs.get("aria-hidden") == "true":
            return ""
        own = self.attrs.get("aria-label") or self.attrs.get("alt", "")
        return own or "".join(c if isinstance(c, str) else c.text() for c in self.children)

    def content(self) -> str:
        """The text of the children; the element itself may be hidden until the script shows it."""
        return "".join(c if isinstance(c, str) else c.text() for c in self.children).strip()

    def inside(self, tag: str) -> Element | None:
        """The nearest ancestor with this tag."""
        above = self.parent
        while above and above.tag != tag:
            above = above.parent
        return above

    def __str__(self) -> str:
        shown = "".join(f' {key}="{self.attrs[key]}"' for key in ("id", "role") if self.attrs.get(key))
        return f"<{self.tag}{shown}>"


class Tree(HTMLParser):
    """Builds the element tree of a page."""

    def __init__(self) -> None:
        super().__init__()
        self.root = Element("", {}, None)
        self.at = self.root

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        element = Element(tag, {key: value or "" for key, value in attrs}, self.at)
        self.at.children.append(element)
        if tag not in VOID:
            self.at = element

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        self.at.children.append(Element(tag, {key: value or "" for key, value in attrs}, self.at))

    def handle_endtag(self, tag: str) -> None:
        open_one = self.at if self.at.tag == tag else self.at.inside(tag)
        if open_one and open_one.parent:
            self.at = open_one.parent

    def handle_data(self, data: str) -> None:
        self.at.children.append(data)


def name_of(element: Element, by_id: dict[str, Element], labels: dict[str, Element]) -> str:
    """The accessible name, in the browsers' order: labelledby, label, <label> or the button's content, title."""
    named_by = [by_id[ref].content() for ref in element.attrs.get("aria-labelledby", "").split() if ref in by_id]
    label = element.inside("label") or labels.get(element.attrs.get("id", ""))
    own = element.content() if element.tag == "button" else label.content() if label else ""
    options = (" ".join(named_by), element.attrs.get("aria-label", ""), own, element.attrs.get("title", ""))
    return next((option.strip() for option in options if option.strip()), "")


def findings(text: str) -> list[str]:
    """Every broken rule of the page, one line each."""
    tree = Tree()
    tree.feed(text)
    tree.close()
    elements = tree.root.walk()
    found: list[str] = []
    if not any(e.tag == "html" and e.attrs.get("lang") for e in elements):
        found.append("<html> has no lang")
    if not any(e.tag == "title" and e.content() and not e.inside("svg") for e in elements):
        found.append("no <title>")
    if not any(e.tag == "main" or e.attrs.get("role") == "main" for e in elements):
        found.append("no <main> landmark")
    if not any(e.tag == "h1" for e in elements):
        found.append("no <h1>")

    ids = Counter(e.attrs["id"] for e in elements if e.attrs.get("id"))
    found += [f'id "{name}" is used {count} times' for name, count in ids.items() if count > 1]
    for element in elements:
        for key in REFERENCES:
            missing = [ref for ref in element.attrs.get(key, "").split() if ref not in ids]
            found += [f'{key} names a missing id: "{ref}"' for ref in missing]

    by_id = {e.attrs["id"]: e for e in elements if e.attrs.get("id")}
    labels = {e.attrs["for"]: e for e in elements if e.tag == "label" and e.attrs.get("for")}
    for element in elements:
        is_control = element.tag in CONTROLS and element.attrs.get("type") != "hidden"
        if not is_control and element.attrs.get("role") not in NAMED_ROLES:
            continue
        name = name_of(element, by_id, labels)
        if not name:
            found.append(f"{element} has no name")
        elif not any(char.isalnum() for char in name):
            found.append(f'{element} has no name in words: "{name}"')

    styles = "".join("".join(map(str, e.children)) for e in elements if e.tag == "style")
    if "prefers-reduced-motion" not in styles:
        found.append("no prefers-reduced-motion rule")
    # Forced colours drop a box-shadow, so a focus style that removes the outline is invisible there.
    for selector, rule in re.findall(r"([^{}]*:focus-visible[^{}]*)\{([^{}]*)\}", styles):
        if re.search(r"outline:\s*(none|0)\s*(!important\s*)?(;|$)", rule):
            found.append(f"focus style without an outline: {selector.strip()}")
    return found


def main(paths: list[str]) -> int:
    """Print the findings of each page; 0 without findings, 1 with some, 2 without a page."""
    if not paths or paths[0] in {"-h", "--help"}:
        print(__doc__)
        return 0 if paths else 2
    lines = [f"{path}: {line}" for path in paths for line in findings(Path(path).read_text(encoding="utf-8"))]
    print("\n".join(lines) or f"{len(paths)} pages: no findings")
    return 1 if lines else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
